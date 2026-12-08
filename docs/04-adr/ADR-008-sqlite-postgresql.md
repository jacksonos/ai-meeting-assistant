---
id: ADR-008
title: SQLite local + PostgreSQL en cloud
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/data-model.md]
---

# ADR-008: SQLite local + PostgreSQL en cloud

## Estado

proposed

## Contexto

Hay configuración y estado locales, y datos de usuarios, sesiones e historial opcional en la nube (§3, §9).

## Decisión

SQLite en el escritorio para configuración y estado. PostgreSQL en el gateway para usuarios, sesiones y datos sujetos a retención. Sin Redis en v1.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- Despliegue simple.
- Falta definir qué dato vive en cada base y cómo se sincronizan.
