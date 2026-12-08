//! Suggestion controller bridging gateway/synthetic suggestion events to the overlay UI.

use std::sync::{Arc, Mutex, MutexGuard};

use copilot_contracts::{
    CopilotEvent, ModelProfile, Suggestion, SuggestionAlternative, SuggestionCancelled,
    SuggestionDepth, SuggestionStatus, SuggestionStyle, TranscriptionLanguageMode,
};
use copilot_transcription_core::realtime_client::{
    GatewayRealtimeClient, SuggestionPreferencesPayload, SuggestionRequestPayload,
};
use tauri::{AppHandle, Emitter};

use crate::overlay::MAIN_WINDOW;
use crate::transcription::TranscriptionController;

pub const SUGGESTION_EVENT: &str = "suggestion://event";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct SuggestionController {
    app: Mutex<Option<AppHandle>>,
    realtime: Mutex<Option<Arc<GatewayRealtimeClient>>>,
    prefs: Mutex<SuggestionPreferencesPayload>,
    active_synthetic: Mutex<Option<(String, String, String)>>,
}

impl SuggestionController {
    pub fn init(&self, app: &AppHandle, transcription: &TranscriptionController) {
        *lock(&self.app) = Some(app.clone());
        if let Some(rt) = transcription.realtime_client() {
            let app_cb = app.clone();
            rt.on_event(Box::new(move |ev: CopilotEvent| {
                if let Err(e) = app_cb.emit_to(MAIN_WINDOW, SUGGESTION_EVENT, ev) {
                    eprintln!("failed to emit {SUGGESTION_EVENT}: {e}");
                }
            }));
            *lock(&self.realtime) = Some(rt);
        }
    }

    pub fn request_suggestion(
        &self,
        transcription: &TranscriptionController,
        session_id: Option<String>,
        question: Option<String>,
    ) -> Result<(), String> {
        let sid = session_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| transcription.status().ok().and_then(|s| s.session_id))
            .unwrap_or_else(|| "local-session".to_string());
        let prefs = lock(&self.prefs).clone();

        if let Some(rt) = lock(&self.realtime).clone() {
            rt.request_suggestion(SuggestionRequestPayload {
                session_id: sid,
                question,
                style: Some(prefs.style),
                depth: Some(prefs.depth),
                language: Some(prefs.language),
                model_profile: Some(prefs.model_profile),
            })?;
            return Ok(());
        }

        // Synthetic / offline dev mode: emit realistic 3-alternative suggestion
        let app = lock(&self.app)
            .clone()
            .ok_or_else(|| "La ventana principal no está lista".to_string())?;

        let id = "sug-synthetic-1".to_string();
        let qid = "q-synthetic-1".to_string();
        *lock(&self.active_synthetic) = Some((id.clone(), sid.clone(), qid.clone()));

        let alts = vec![
            SuggestionAlternative {
                rank: std::num::NonZero::new(1).unwrap(),
                label: "Opción 1".try_into().unwrap(),
                text: "Podemos mantener la latencia P95 bajo 2,5 s con detección heurística y streaming.".into(),
            },
            SuggestionAlternative {
                rank: std::num::NonZero::new(2).unwrap(),
                label: "Opción 2".try_into().unwrap(),
                text: "El presupuesto actual reserva <300 ms para detección y ~1 s para el primer token.".into(),
            },
            SuggestionAlternative {
                rank: std::num::NonZero::new(3).unwrap(),
                label: "Opción 3".try_into().unwrap(),
                text: "Si hay picos de carga, el router cambia automáticamente al perfil ultra rápido.".into(),
            },
        ];

        let started = CopilotEvent::SuggestionStarted(Suggestion {
            id: id.as_str().try_into().unwrap(),
            session_id: sid.as_str().try_into().unwrap(),
            question_id: qid.as_str().try_into().unwrap(),
            style: prefs.style,
            depth: prefs.depth,
            model_id: "fake:synthetic".try_into().unwrap(),
            status: SuggestionStatus::Streaming,
            alternatives: Vec::new(),
            timestamp: 1,
        });
        let _ = app.emit_to(MAIN_WINDOW, SUGGESTION_EVENT, started);

        let completed = CopilotEvent::SuggestionCompleted(Suggestion {
            id: id.as_str().try_into().unwrap(),
            session_id: sid.as_str().try_into().unwrap(),
            question_id: qid.as_str().try_into().unwrap(),
            style: prefs.style,
            depth: prefs.depth,
            model_id: "fake:synthetic".try_into().unwrap(),
            status: SuggestionStatus::Completed,
            alternatives: alts,
            timestamp: 2,
        });
        let _ = app.emit_to(MAIN_WINDOW, SUGGESTION_EVENT, completed);
        *lock(&self.active_synthetic) = None;
        Ok(())
    }

    pub fn cancel_suggestion(
        &self,
        transcription: &TranscriptionController,
        session_id: Option<String>,
    ) -> Result<(), String> {
        let sid = session_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| transcription.status().ok().and_then(|s| s.session_id))
            .unwrap_or_else(|| "local-session".to_string());

        if let Some(rt) = lock(&self.realtime).clone() {
            return rt.cancel_suggestion(&sid);
        }

        if let Some((id, active_sid, qid)) = lock(&self.active_synthetic).take()
            && let Some(app) = lock(&self.app).as_ref()
        {
            let ev = CopilotEvent::SuggestionCancelled(SuggestionCancelled {
                id: id.as_str().try_into().unwrap(),
                session_id: active_sid.as_str().try_into().unwrap(),
                question_id: qid.as_str().try_into().unwrap(),
            });
            let _ = app.emit_to(MAIN_WINDOW, SUGGESTION_EVENT, ev);
        }
        Ok(())
    }

    pub fn set_preferences(
        &self,
        style: SuggestionStyle,
        depth: SuggestionDepth,
        language: TranscriptionLanguageMode,
        model_profile: ModelProfile,
    ) -> Result<SuggestionPreferencesPayload, String> {
        let next = SuggestionPreferencesPayload {
            style,
            depth,
            language,
            model_profile,
        };
        *lock(&self.prefs) = next.clone();
        if let Some(rt) = lock(&self.realtime).clone() {
            return rt.set_preferences(&next);
        }
        Ok(next)
    }
}
