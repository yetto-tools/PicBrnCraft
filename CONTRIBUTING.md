# Contribuir a PicBrnCraft

## Flujo de ramas

El flujo de integración del proyecto es:

```text
feat/*  bug/*  fix/*  ui/*  ...
          \      |      /
             develop
                |
             release
                |
               main
```

- Las nuevas funciones se desarrollan en ramas `feat/*`.
- Los errores se corrigen en ramas `bug/*` o `fix/*`.
- Los cambios visuales se desarrollan en ramas `ui/*`.
- Otras ramas de trabajo deben indicar claramente su propósito.
- Las ramas de trabajo se integran primero en `develop` para revisión y pruebas.
- Cuando el conjunto de cambios esté listo, se prepara una rama `release/*` desde `develop`.
- Una versión validada se integra en `main`.
- No se deben desarrollar cambios directamente sobre `main`, `release` ni `develop`.

Antes de integrar una rama, actualiza las referencias remotas, revisa los cambios y ejecuta las pruebas disponibles.
