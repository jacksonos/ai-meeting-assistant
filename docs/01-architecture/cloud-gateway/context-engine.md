---
title: Context Engine
source: §4.4
status: proposed
related: [suggestion-engine.md, ../data-model.md]
---

# Context Engine

Tres niveles de contexto:

| Nivel          | Contenido                                                               | Persistencia                                         |
| -------------- | ----------------------------------------------------------------------- | ---------------------------------------------------- |
| Working Memory | Últimos 30–90 s, pregunta actual, hablante, contexto inmediato          | Memoria del gateway                                  |
| Session Memory | Resumen acumulado, decisiones, temas, preguntas pendientes, compromisos | Memoria del gateway; persistencia sujeta a retención |
| User Knowledge | Perfil profesional, preferencias, proyectos, documentación autorizada   | Tabla `user_knowledge`                               |

## Reglas

- La memoria de usuario es configurable y **no** se confunde con el historial completo de reuniones.
- El usuario puede **consultar, editar y eliminar** su memoria.
