# AI Meeting Copilot
## Arquitectura técnica y plan de implementación

**Versión:** 1.0  
**Fecha:** 2026-12-08  
**Estado:** Propuesta arquitectónica  
**Plataforma objetivo:** Windows 11  
**Alcance:** Professional Edition

---

## 1. Visión del producto

AI Meeting Copilot es una aplicación de escritorio que escucha el audio de reuniones en tiempo real, comprende el contexto de la conversación y propone respuestas breves y contextualizadas mediante un overlay flotante.

El producto se plantea como un **copiloto de baja latencia**, no como un agente autónomo pesado. Su flujo principal es escuchar, comprender y sugerir. Las tareas complejas —investigación, consulta de documentación o análisis de código— se delegan opcionalmente a agentes.

### Decisiones de producto

| Decisión | Definición |
|---|---|
| Sistema operativo | Windows 11 |
| Captura de audio | Audio del sistema + micrófono |
| Procesamiento | Cloud |
| Integración IA | APIs + agentes CLI |
| Screen sharing | Exclusión de capturas compatibles |
| Alcance | Professional |

### Requisitos principales

- Capturar audio del sistema y micrófono simultáneamente.
- Transcribir audio de forma incremental.
- Mantener contexto inmediato y acumulado de la reunión.
- Detectar preguntas e intervenciones relevantes.
- Proponer hasta tres respuestas rápidas.
- Mostrar las sugerencias en un overlay flotante.
- Permitir mostrar, ocultar, pausar y solicitar respuestas mediante atajos.
- Intercambiar proveedores de transcripción y modelos LLM.
- Integrar agentes locales como Claude Code y Codex.
- No almacenar audio por defecto.
- Permitir configurar la retención de transcripciones e historial.

---

## 2. Arquitectura de alto nivel

Se propone una arquitectura **Local Desktop Runtime + Cloud AI Gateway + Local Agent Bridge**.

La aplicación local gestiona ventanas, audio, atajos, dispositivos y experiencia de usuario. El gateway cloud coordina transcripción, contexto y generación de respuestas. Los agentes de programación se ejecutan preferentemente en la PC del usuario para acceder a repositorios y herramientas locales sin exponerlos innecesariamente a un servidor remoto.

```mermaid
flowchart TB
    subgraph Desktop["Windows Desktop Runtime"]
        UI["Overlay UI<br/>React + Tauri"]
        WM["Window Manager<br/>Rust + Win32"]
        AE["Audio Engine<br/>WASAPI + VAD"]
        SM["Session Manager<br/>State + Context"]
        AB["Local Agent Bridge"]
        UI <--> SM
        WM <--> UI
        AE --> SM
        SM <--> AB
    end

    subgraph Cloud["Cloud AI Gateway"]
        API["Fastify API"]
        WS["WebSocket Gateway"]
        ASR["Transcription Service"]
        CE["Context Engine"]
        LR["LLM Router"]
        AO["Agent Orchestrator"]
        DB[("PostgreSQL")]
        API <--> WS
        WS <--> ASR
        ASR --> CE
        CE --> LR
        CE --> DB
        LR --> WS
        AO <--> WS
    end

    subgraph Providers["External Providers"]
        STT["ASR Provider"]
        LLM["Claude / OpenAI / Gemini"]
    end

    subgraph LocalAgents["Local Agents"]
        CC["Claude Code"]
        CX["Codex App Server"]
        OT["Other adapters"]
    end

    AE <-->|"Audio streaming"| WS
    SM <-->|"Events / suggestions"| WS
    AB <-->|"Authenticated outbound connection"| AO
    ASR <--> STT
    LR <--> LLM
    AB <--> CC
    AB <--> CX
    AB <--> OT
```

### Principios arquitectónicos

1. **Separación local/cloud:** las funciones nativas de Windows permanecen locales.
2. **Fast Path y Agent Path:** las respuestas rápidas no dependen de agentes CLI.
3. **Provider-agnostic:** los proveedores se integran mediante adapters.
4. **Streaming first:** audio, transcripción y respuestas utilizan flujos incrementales.
5. **Privacy by default:** no se conserva audio por defecto y la retención textual es configurable.
6. **Explicit authorization:** una transcripción no puede disparar por sí sola comandos o acciones de agentes.

---

## 3. Stack tecnológico

| Capa | Tecnología propuesta | Responsabilidad |
|---|---|---|
| Desktop shell | Tauri 2 | Ciclo de vida de la aplicación |
| Frontend | React + TypeScript | Overlay y configuración |
| Styling | Tailwind CSS | Sistema visual |
| Native core | Rust | Audio, ventanas y coordinación |
| Windows integration | Win32 API | Ventanas, atajos y captura |
| Audio capture | WASAPI | Loopback + micrófono |
| Audio processing | Rust | Resampling, buffers y VAD |
| Transport | WebSocket seguro | Audio y eventos en streaming |
| Cloud gateway | Node.js + TypeScript | Orquestación |
| HTTP API | Fastify | Endpoints |
| Streaming | WebSocket / SSE | Transcripciones y respuestas |
| Cloud database | PostgreSQL | Usuarios y sesiones |
| Local database | SQLite | Configuración y estado |
| Local secrets | Windows Credential Manager | API keys y credenciales |

### Decisiones de implementación

- Rust para el núcleo nativo y la integración con Windows.
- TypeScript para el gateway y los adapters de proveedores.
- React para iterar rápidamente en la experiencia de usuario.
- No introducir Kubernetes, Redis ni microservicios separados en la primera versión.
- No utilizar Python como dependencia obligatoria del producto.

---

## 4. Aplicación de escritorio

### 4.1. Estructura interna

La aplicación tendrá módulos independientes:

- **Overlay UI:** visualización de estado, transcripciones y sugerencias.
- **Window Manager:** transparencia, always-on-top, exclusión de capturas y estados de ventana.
- **Audio Engine:** captura, normalización, VAD y buffering.
- **Session Manager:** ciclo de vida de reuniones y estado.
- **Local Agent Bridge:** comunicación con agentes locales.
- **Settings:** preferencias, modelos, dispositivos y privacidad.

### 4.2. Audio Engine

Se utilizará WASAPI desde Rust para capturar dos fuentes independientes:

1. **System Audio — WASAPI Loopback:** audio reproducido por el dispositivo de salida, incluyendo la reunión.
2. **Microphone — WASAPI Capture:** voz del usuario.

Los dos canales deben permanecer separados hasta la transcripción.

Ventajas:

- Diferenciar la voz del usuario de la de los participantes remotos.
- Evitar duplicación accidental de audio.
- Facilitar speaker attribution y análisis de turnos.
- Permitir activar o desactivar cada canal independientemente.

#### Pipeline de audio

```text
System Audio (WASAPI Loopback) ─┐
                                ├─> Audio Normalizer
Microphone (WASAPI Capture) ────┘
                                      |
                                      v
                                VAD / Buffer
                                      |
                                      v
                              Secure Cloud Stream
                                      |
                                      v
                             Separate ASR streams
```

#### Requisitos técnicos

- PCM16 como formato normalizado de transporte.
- Resampling y conversión de canales según el proveedor ASR.
- 24 kHz mono como formato de referencia cuando el proveedor lo requiera.
- Buffers de corta duración.
- Voice Activity Detection local.
- Backpressure para evitar acumulación de audio.
- Reconexión automática.
- Selección y cambio de dispositivos.
- Manejo de desconexiones de Bluetooth y dispositivos predeterminados.
- Pausa y reanudación inmediata.

No se debe grabar toda la reunión en un archivo local como requisito del pipeline.

### 4.3. Transcription Engine

Para el primer prototipo se propone evaluar OpenAI Realtime Transcription, con `gpt-live-transcribe`, por su soporte de transcripción incremental y transporte en streaming. El proveedor debe permanecer intercambiable.

La implementación debe normalizar los resultados:

```typescript
interface TranscriptSegment {
  id: string;
  sessionId: string;
  source: "system" | "microphone";
  text: string;
  timestamp: number;
  status: "partial" | "final";
  language?: string;
}
```

Los eventos parciales y finales deben actualizar el mismo segmento mediante su identificador. No deben representarse como mensajes independientes duplicados.

### 4.4. Context Engine

Se proponen tres niveles de contexto:

| Nivel | Contenido |
|---|---|
| Working Memory | Últimos 30–90 segundos, pregunta actual, hablante y contexto inmediato |
| Session Memory | Resumen acumulado, decisiones, temas, preguntas pendientes y compromisos |
| User Knowledge | Perfil profesional, preferencias, proyectos y documentación autorizada |

La memoria de usuario será configurable y no se confundirá con el historial completo de reuniones. Se debe poder consultar, editar y eliminar.

### 4.5. Suggestion Engine

No se debe llamar al LLM por cada fragmento de transcripción.

El sistema debe detectar oportunidades de respuesta y generar sugerencias solo cuando haya contexto suficiente.

```text
Transcript Event
      |
      v
Question / Intent Detector
      |
      v
Context Builder
      |
      v
LLM Router
      |
      v
Response Generator
      |
      v
Suggestion Ranking
      |
      v
Desktop Overlay
```

Funciones necesarias:

- Detección de preguntas e intervenciones relevantes.
- Debounce y deduplicación.
- Identificador de pregunta.
- Cancelación de generaciones obsoletas.
- Streaming de respuesta.
- Priorización de preguntas directas.
- Solicitud manual de respuesta mediante atajo.
- Hasta tres alternativas de respuesta.

Perfiles de respuesta:

- Técnica.
- Ejecutiva.
- Breve y natural.
- Explicativa.
- Español o inglés.

---

## 5. Overlay y Windows Integration

### 5.1. Estados visuales

| Estado | Comportamiento |
|---|---|
| Compact | Indicador de escucha y última sugerencia |
| Expanded | Transcripción y respuestas alternativas |
| Hidden | Ventana oculta |

### 5.2. Exclusión de capturas

Se propone utilizar la API Win32:

`SetWindowDisplayAffinity(HWND, WDA_EXCLUDEFROMCAPTURE)`

`WDA_EXCLUDEFROMCAPTURE` está disponible desde Windows 10 versión 2004. Su comportamiento depende del mecanismo de captura utilizado; no garantiza invisibilidad universal ni funciona como DRM.

Mecanismos complementarios:

1. Exclusión nativa de captura.
2. Atajo para ocultar instantáneamente.
3. Modo privado con ocultación manual o bajo control del usuario.

No se debe prometer que la ventana será invisible en todos los métodos de grabación, captura o transmisión. Se deben probar las plataformas y mecanismos concretos.

### 5.3. Atajos iniciales

| Atajo propuesto | Acción |
|---|---|
| Ctrl + Shift + Space | Mostrar / ocultar |
| Ctrl + Shift + M | Pausar / reanudar audio |
| Ctrl + Enter | Solicitar nueva respuesta |
| Ctrl + Shift + A | Activar modo Agent |
| Esc | Cerrar vista expandida |

Los atajos deben ser configurables y detectar conflictos con otras aplicaciones.

---

## 6. AI Gateway

El gateway no será un simple proxy HTTP. Será el centro de coordinación de proveedores, contexto, sesiones, sugerencias y agentes.

### 6.1. Fast Path

El Fast Path genera respuestas rápidas mediante llamadas directas a APIs de modelos.

```text
Question
   |
   v
Context Builder
   |
   v
Model Router
   |
   +-- Claude API
   +-- OpenAI API
   +-- Gemini API
   |
   v
Streaming Suggestion
```

No necesita agentes, herramientas ni ejecución de comandos.

Contrato común:

```typescript
interface LLMProvider {
  generate(input: GenerateRequest): AsyncIterable<LLMEvent>;
  cancel(requestId: string): Promise<void>;
}
```

Perfiles de selección:

- Ultra Fast: modelo pequeño y rápido.
- Balanced: modelo general.
- Advanced: modelo de razonamiento.
- Custom: proveedor y modelo manual.

Los identificadores concretos de modelos deben configurarse, no quedar acoplados al código.

### 6.2. Agent Path

El Agent Path se utiliza para tareas complejas:

- Consultar repositorios.
- Revisar documentación.
- Analizar código.
- Investigar soluciones.
- Consultar archivos de proyectos.
- Preparar respuestas que requieran información externa.

### 6.3. Local Agent Bridge

Los agentes de programación deben ejecutarse preferentemente en la PC del usuario, porque necesitan acceso a repositorios, archivos, herramientas y entornos locales.

```text
Cloud Agent Orchestrator
          |
          | Authenticated outbound connection
          v
Local Agent Bridge (Windows)
          |
          +-- Claude Code adapter
          +-- Codex App Server adapter
          +-- Other adapters
```

El gateway podrá solicitar una tarea al Agent Bridge, pero la ejecución real ocurrirá localmente. La conexión será saliente desde Windows para evitar exponer un servidor local a Internet.

#### Contrato de adapter

```typescript
interface AgentAdapter {
  id: string;
  name: string;
  capabilities: AgentCapability[];

  connect(): Promise<void>;

  execute(
    request: AgentRequest
  ): AsyncIterable<AgentEvent>;

  cancel(taskId: string): Promise<void>;

  disconnect(): Promise<void>;
}
```

Integraciones propuestas:

| Agente | Integración |
|---|---|
| Claude Code | Agent SDK oficial o interfaz programática soportada |
| Codex | App Server |
| Antigravity | Adapter experimental, sujeto a disponibilidad de interfaz soportada |
| Otros | CLI, SDK o protocolo compatible |

No se debe construir un adapter que ejecute comandos arbitrarios provenientes de una transcripción. Las tareas de agentes deben requerir autorización explícita, permisos limitados, timeouts, cancelación y aislamiento.

---

## 7. Cloud Gateway: módulos y API

### 7.1. Módulos

```text
ai-gateway/
├── src/
│   ├── modules/
│   │   ├── authentication/
│   │   ├── sessions/
│   │   ├── transcription/
│   │   ├── context/
│   │   ├── suggestions/
│   │   ├── llm-router/
│   │   ├── agents/
│   │   └── usage/
│   ├── providers/
│   │   ├── transcription/
│   │   │   ├── openai/
│   │   │   └── provider.interface.ts
│   │   ├── llm/
│   │   │   ├── anthropic/
│   │   │   ├── openai/
│   │   │   ├── google/
│   │   │   └── llm.interface.ts
│   ├── infrastructure/
│   │   ├── database/
│   │   ├── websocket/
│   │   ├── logging/
│   │   └── security/
│   └── main.ts
└── tests/
```

Se recomienda arquitectura hexagonal:

- **Domain:** reglas de negocio.
- **Application:** casos de uso.
- **Infrastructure:** APIs, base de datos y conexiones.
- **Presentation:** HTTP y WebSockets.

### 7.2. REST API inicial

| Método | Endpoint | Función |
|---|---|---|
| POST | `/v1/sessions` | Crear reunión |
| POST | `/v1/sessions/:id/finish` | Finalizar sesión |
| GET | `/v1/sessions/:id` | Consultar sesión |
| GET | `/v1/models` | Modelos disponibles |
| GET | `/v1/agents` | Agentes disponibles |
| POST | `/v1/suggestions` | Solicitar respuesta |
| POST | `/v1/agents/tasks` | Crear tarea de agente |
| GET | `/v1/usage` | Consultar consumo |

WebSocket:

```text
wss://api.example.com/v1/realtime
```

### 7.3. Eventos principales

```typescript
type CopilotEvent =
  | { type: "transcript.delta"; payload: TranscriptSegment }
  | { type: "transcript.final"; payload: TranscriptSegment }
  | { type: "question.detected"; payload: Question }
  | { type: "suggestion.started"; payload: Suggestion }
  | { type: "suggestion.delta"; payload: SuggestionDelta }
  | { type: "suggestion.completed"; payload: Suggestion }
  | { type: "agent.started"; payload: AgentTask }
  | { type: "agent.progress"; payload: AgentProgress }
  | { type: "agent.completed"; payload: AgentResult }
  | { type: "error"; payload: ErrorInfo };
```

El frontend debe permanecer desacoplado de los proveedores de IA mediante estos contratos.

---

## 8. Seguridad y privacidad

El producto procesa audio de reuniones y puede acceder a proyectos de software. La seguridad debe formar parte del diseño desde el primer milestone.

| Elemento | Protección |
|---|---|
| Audio | Transporte TLS |
| API keys del usuario | Windows Credential Manager |
| Secretos del gateway | Secret manager cloud |
| Sesiones | Tokens de corta duración |
| Agentes | Allowlist de herramientas y permisos |
| Repositorios | Acceso explícitamente autorizado |
| Transcripciones | Retención configurable |
| Logs | No registrar contenido sensible |
| Base de datos | Cifrado en reposo y controles de acceso |

### Política predeterminada

- No almacenar audio.
- No conservar transcripciones completas después de la sesión salvo configuración expresa.
- No registrar contenido sensible en logs.
- Permitir pausar la captura inmediatamente.
- Mostrar indicadores claros de captura y procesamiento.
- Respetar las políticas de la reunión y el consentimiento aplicable.
- No ejecutar acciones de agentes sin autorización explícita.

---

## 9. Modelo de datos

Se utilizará PostgreSQL en cloud y SQLite local.

Entidades principales:

```text
users
  id
  email
  preferences
  created_at

sessions
  id
  user_id
  started_at
  ended_at
  status

transcript_segments
  id
  session_id
  source
  text
  timestamp
  status

suggestions
  id
  session_id
  question_id
  content
  model_id

agent_tasks
  id
  session_id
  agent_id
  status
  result

user_knowledge
  id
  user_id
  category
  content
  updated_at

model_configurations
  id
  user_id
  provider
  model
  profile
```

Las transcripciones, sugerencias e historial deben ser opcionales y estar sujetos a las preferencias de retención.

El contexto activo de una reunión se mantendrá en memoria del gateway inicialmente. No se escribirá cada token en PostgreSQL. Redis no es necesario para el primer despliegue.

---

## 10. Plan de implementación

Estimaciones orientativas para un desarrollador trabajando con asistencia de agentes de código. No incluyen tiempos de espera de revisiones externas ni certificación comercial.

| Milestone | Trabajo | Estimación |
|---|---|---:|
| M0 | Arquitectura y skeleton | 2–3 días |
| M1 | Desktop y overlay | 3–5 días |
| M2 | Captura de audio | 4–6 días |
| M3 | Transcripción cloud | 3–5 días |
| M4 | Context y suggestions | 4–6 días |
| M5 | Gateway y proveedores | 4–6 días |
| M6 | Agent Bridge | 5–7 días |
| M7 | Seguridad, pruebas y packaging | 4–6 días |

**Estimación global:** aproximadamente 5–8 semanas, dependiendo de la complejidad de la captura de audio y las integraciones.

### M0 — Architecture Foundation

Objetivo: establecer las bases del proyecto.

Entregables:

- Monorepo.
- Tauri + React + Rust.
- Backend Fastify.
- Contratos compartidos.
- Configuración TypeScript.
- Linting, formatting y tests.
- CI inicial.

### M1 — Desktop Overlay

Criterios de aceptación:

- Aplicación ejecutable en Windows.
- Ventana transparente.
- Always on top.
- Tres estados visuales.
- Atajos globales.
- Exclusión de capturas probada.
- Consumo de recursos medido.

No avanzar sin validar la exclusión de captura en escenarios reales de compartir pantalla.

### M2 — Audio Engine

Criterios:

- Capturar audio del sistema.
- Capturar micrófono.
- Seleccionar dispositivos.
- Manejar cambios de dispositivo.
- Evitar bloqueos de interfaz.
- Pausar y reanudar.
- Manejar desconexiones.

### M3 — Transcription

Criterios:

- Transcripción incremental.
- Español e inglés.
- Dos fuentes identificables.
- Manejo de eventos parciales y finales.
- Recuperación de conexión.
- Contexto técnico configurable.

Prueba: reunión simulada con dos personas hablando, interrupciones, términos técnicos y cambios entre español e inglés.

### M4 — Suggestion Engine

Criterios:

- Detección automática de preguntas.
- Respuestas contextuales.
- Tres alternativas.
- Streaming de texto.
- Cancelación de respuestas anteriores.
- Configuración de personalidad y profundidad.

### M5 — AI Gateway

Criterios:

- API unificada.
- Dos proveedores LLM iniciales.
- Un proveedor ASR.
- Model routing.
- Gestión de credenciales.
- Control de consumo.
- Observabilidad de latencia.

### M6 — Agent Bridge

Criterios:

- Registro de agentes.
- Conexión segura.
- Integración inicial Codex.
- Integración inicial Claude Code.
- Ejecución de tareas autorizadas.
- Progreso y cancelación.
- Manejo de errores y timeouts.

### M7 — Professional Release

Criterios:

- Instalador Windows.
- Actualizaciones.
- Configuración persistente.
- Historial opcional.
- Gestión de modelos.
- Seguridad.
- Pruebas prolongadas.
- Documentación.

---

## 11. Rendimiento y métricas

Los siguientes valores son objetivos iniciales de ingeniería, no garantías.

| Métrica | Objetivo |
|---|---:|
| Inicio de aplicación | < 3 s |
| CPU en idle | < 3% |
| RAM en idle | < 150 MB |
| Detección de pregunta | < 300 ms después de tener contexto suficiente |
| Primera respuesta visible | P95 < 2.5 s |
| Actualización del overlay | < 100 ms |
| Reconexión de red | < 5 s |

Separar la latencia en:

```text
Audio Capture
    |
    v
Transcription Latency
    |
    v
Question Detection
    |
    v
LLM Time To First Token
    |
    v
Rendering Latency
```

También medir:

- Coste por minuto de reunión.
- Coste por sugerencia.
- Tokens de entrada y salida.
- Errores de transcripción.
- Tasa de preguntas detectadas correctamente.
- Tasa de sugerencias descartadas.
- Desconexiones y recuperación.

---

## 12. Estrategia de costes

Como referencia inicial, la tarifa publicada para `gpt-live-transcribe` se indicó en USD 0.017 por minuto de audio. Debe verificarse nuevamente antes de implementar o presupuestar, ya que los precios pueden cambiar.

Ejemplo de coste para un solo flujo:

| Uso | Coste estimado |
|---|---:|
| 1 hora | USD 1.02 |
| 20 horas | USD 20.40 |
| 40 horas | USD 40.80 |
| 80 horas | USD 81.60 |

No incluye LLM, gateway, almacenamiento ni impuestos. Dos flujos procesados por separado podrían aproximadamente duplicar el coste de transcripción.

Optimizaciones:

- Transcribir ambos canales por separado cuando sea necesario.
- Detectar eco y duplicados.
- Activar/desactivar canales independientemente.
- Evitar llamadas al LLM por cada fragmento.
- Utilizar modelos pequeños para detección y respuestas rápidas.
- Reservar modelos avanzados y agentes para tareas complejas.

---

## 13. Decisiones arquitectónicas (ADR)

| ADR | Decisión | Estado |
|---|---|---|
| ADR-001 | Tauri 2 + React | Propuesta |
| ADR-002 | Rust para native core | Propuesta |
| ADR-003 | WASAPI para audio | Propuesta |
| ADR-004 | Cloud transcription | Propuesta |
| ADR-005 | AI Gateway independiente | Propuesta |
| ADR-006 | Fast Path / Agent Path | Propuesta |
| ADR-007 | Agent Bridge local | Propuesta |
| ADR-008 | SQLite + PostgreSQL | Propuesta |
| ADR-009 | Exclusión Win32 de captura | Propuesta |
| ADR-010 | No almacenar audio por defecto | Propuesta |

Cada ADR debe documentar:

- Contexto.
- Decisión.
- Alternativas consideradas.
- Consecuencias.
- Estado: proposed, accepted, deprecated o superseded.

---

## 14. Estructura del repositorio

```text
meeting-copilot/
├── apps/
│   ├── desktop/
│   │   ├── src/
│   │   │   ├── components/
│   │   │   ├── features/
│   │   │   │   ├── overlay/
│   │   │   │   ├── meeting/
│   │   │   │   ├── transcription/
│   │   │   │   ├── suggestions/
│   │   │   │   └── settings/
│   │   │   └── stores/
│   │   └── src-tauri/
│   │       └── src/
│   │           ├── audio/
│   │           ├── windows/
│   │           ├── hotkeys/
│   │           ├── commands/
│   │           └── main.rs
│   └── gateway/
│       └── src/
│           ├── modules/
│           ├── providers/
│           └── infrastructure/
├── packages/
│   ├── contracts/
│   ├── shared-types/
│   ├── agent-protocol/
│   └── ui/
├── docs/
│   ├── architecture/
│   ├── adr/
│   ├── api/
│   └── threat-model.md
├── infrastructure/
└── pnpm-workspace.yaml
```

---

## 15. Primer entregable: Proof of Concept

No se debe comenzar implementando todos los módulos simultáneamente.

El primer objetivo es demostrar que la aplicación puede capturar, procesar y presentar información sin interferir con la reunión.

### Desktop Audio + Overlay

- [ ] Crear aplicación Tauri + React.
- [ ] Crear ventana flotante transparente.
- [ ] Implementar always on top.
- [ ] Implementar `WDA_EXCLUDEFROMCAPTURE`.
- [ ] Capturar audio del sistema con WASAPI.
- [ ] Capturar micrófono simultáneamente.
- [ ] Mostrar indicador de actividad de audio.
- [ ] Probar exclusión en Teams, Meet y Zoom.

### Criterio de salida del PoC

El PoC se considera exitoso cuando:

1. La aplicación se ejecuta de forma estable en Windows.
2. El overlay permanece encima de otras ventanas.
3. El audio del sistema y el micrófono se capturan simultáneamente.
4. Los dos canales se identifican por separado.
5. La captura puede pausarse y reanudarse.
6. La exclusión de captura funciona en los escenarios documentados y sus limitaciones están registradas.
7. El consumo de CPU y memoria está medido.

Después de validar el PoC, desarrollar el pipeline de transcripción y finalmente el motor de respuestas.

---

## 16. Documentación y trabajo con agentes de código

Antes de implementar, crear estos documentos:

| Documento | Propósito |
|---|---|
| `PRD.md` | Requisitos funcionales y no funcionales |
| `ARCHITECTURE.md` | Componentes, límites, flujos y dependencias |
| `IMPLEMENTATION_PLAN.md` | Milestones, tareas y aceptación |
| `AGENTS.md` | Instrucciones generales para agentes |
| `docs/adr/` | Decisiones arquitectónicas |
| `docs/api/` | Contratos de comunicación |
| `docs/threat-model.md` | Seguridad y privacidad |

### Reglas para los agentes de desarrollo

1. No cambiar decisiones arquitectónicas sin documentar una propuesta ADR.
2. Trabajar por milestone y tareas pequeñas.
3. No implementar proveedores directamente en el dominio.
4. Mantener contratos compartidos entre desktop y gateway.
5. Escribir pruebas para lógica de negocio y adapters.
6. No almacenar audio por defecto.
7. No ejecutar comandos de agentes a partir de transcripciones sin autorización.
8. No avanzar al siguiente milestone si fallan los criterios de aceptación.
9. Documentar limitaciones de Windows y de los proveedores.
10. Mantener un registro de decisiones, pruebas y deuda técnica.

---

## 17. Conclusión

La arquitectura recomendada queda definida así:

**Desktop**
- Tauri 2 + React + TypeScript.
- Rust + WASAPI + Win32.

**Cloud**
- Node.js + Fastify.
- WebSocket.
- PostgreSQL.
- ASR + LLM Gateway.

**Agents**
- Local Agent Bridge.
- Codex App Server.
- Claude Code SDK / integración programática.
- Adapters extensibles.

**Principios**
- Low latency.
- Modular providers.
- Privacy by default.
- Agent extensibility.
- Windows-native integration.

La prioridad inmediata es construir y validar el Proof of Concept de Windows. La captura simultánea de audio y la exclusión de captura deben probarse antes de invertir en el resto del sistema.
