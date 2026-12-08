---
title: Arquitectura de alto nivel
source: §2
status: proposed
related: [tech-stack.md, ../04-adr/README.md]
---

# Arquitectura de alto nivel

> **Decisiones vigentes que modifican el plan original:**
>
> - [ADR-011](../04-adr/ADR-011-v1-fast-path-only.md): la v1 no incluye Agent Bridge, Agent Orchestrator ni agentes locales (en el diagrama, solo para versiones posteriores).
> - [ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md): el audio va directo del escritorio al ASR con token temporal; el gateway recibe solo texto.

Patrón: **Local Desktop Runtime + Cloud AI Gateway + Local Agent Bridge**.

- **Local (Windows):** ventanas, audio, atajos, dispositivos y UX.
- **Cloud (Gateway):** coordina transcripción, contexto y generación de respuestas.
- **Agentes:** se ejecutan preferentemente en la PC del usuario, para acceder a repos y herramientas locales sin exponerlos a un servidor remoto.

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
        WS --> CE
        API -->|"Token temporal"| ASR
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

    AE <-->|"Audio streaming (token temporal, ADR-012)"| STT
    SM -->|"Transcript text"| WS
    SM <-->|"Events / suggestions"| WS
    AB <-->|"Authenticated outbound connection"| AO
    ASR -.->|"Emite token"| STT
    LR <--> LLM
    AB <--> CC
    AB <--> CX
    AB <--> OT
```

## Componentes

| Componente                 | Lado    | Doc                                                                      |
| -------------------------- | ------- | ------------------------------------------------------------------------ |
| Overlay UI, Window Manager | Desktop | [desktop/overlay-windows.md](desktop/overlay-windows.md)                 |
| Audio Engine               | Desktop | [desktop/audio-engine.md](desktop/audio-engine.md)                       |
| Session Manager, Settings  | Desktop | [desktop/overview.md](desktop/overview.md)                               |
| Local Agent Bridge         | Desktop | [cloud-gateway/agents.md](cloud-gateway/agents.md)                       |
| API, WebSocket Gateway     | Cloud   | [cloud-gateway/overview.md](cloud-gateway/overview.md)                   |
| Transcription Service      | Cloud   | [cloud-gateway/transcription.md](cloud-gateway/transcription.md)         |
| Context Engine             | Cloud   | [cloud-gateway/context-engine.md](cloud-gateway/context-engine.md)       |
| LLM Router / Suggestions   | Cloud   | [cloud-gateway/suggestion-engine.md](cloud-gateway/suggestion-engine.md) |
| Agent Orchestrator         | Cloud   | [cloud-gateway/agents.md](cloud-gateway/agents.md)                       |

## Principios arquitectónicos

1. **Separación local/cloud:** las funciones nativas de Windows permanecen locales.
2. **Fast Path y Agent Path:** las respuestas rápidas no dependen de agentes CLI.
3. **Provider-agnostic:** los proveedores se integran mediante adapters.
4. **Streaming first:** audio, transcripción y respuestas usan flujos incrementales.
5. **Privacy by default:** no se conserva audio por defecto; la retención textual es configurable.
6. **Explicit authorization:** una transcripción no puede disparar por sí sola comandos o acciones de agentes.
