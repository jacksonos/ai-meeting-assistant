---
title: Seguridad y privacidad
source: §8
status: proposed
related:
  [
    ../04-adr/ADR-010-no-audio-storage.md,
    ../01-architecture/cloud-gateway/agents.md,
    ../01-architecture/data-model.md,
  ]
---

# Seguridad y privacidad

El producto procesa audio de reuniones y puede acceder a proyectos de software. La seguridad forma parte del diseño **desde el primer milestone**.

## Controles

| Elemento             | Protección                              |
| -------------------- | --------------------------------------- |
| Audio                | Transporte TLS                          |
| API keys del usuario | Windows Credential Manager              |
| Secretos del gateway | Secret manager cloud                    |
| Sesiones             | Tokens de corta duración                |
| Agentes              | Allowlist de herramientas y permisos    |
| Repositorios         | Acceso explícitamente autorizado        |
| Transcripciones      | Retención configurable                  |
| Logs                 | No registrar contenido sensible         |
| Base de datos        | Cifrado en reposo y controles de acceso |

## Política predeterminada (invariantes)

1. No almacenar audio.
2. No conservar transcripciones completas tras la sesión salvo configuración expresa.
3. No registrar contenido sensible en logs.
4. Permitir pausar la captura inmediatamente.
5. Mostrar indicadores claros de captura y procesamiento.
6. Respetar las políticas de la reunión y el consentimiento aplicable.
7. No ejecutar acciones de agentes sin autorización explícita.

> Documento pendiente: `threat-model.md` (ver [documentation-plan](../07-process/documentation-plan.md)). Riesgos legales/consentimiento y retención de proveedores: [open-issues OI-07](../08-review/open-issues.md#oi-07).
