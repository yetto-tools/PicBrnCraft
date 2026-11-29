# Arquitectura

Un solo binario Rust (egui/eframe) con ventana y línea de comandos.

```
gui.rs ─┐
        ├─> ops::run ─> protocol::K150<L: Link> ─┬─ SerialLink (puerto COM)
cli.rs ─┘                                        ├─ pl2303::Pl2303Link (USB / WinUSB)
   ▲                                             └─ sim::SimLink
vscode-extension (ejecuta PicBrnCraft cli … --json)
```

| Archivo (`app/src`) | Responsabilidad |
|---|---|
| `ops.rs` | Secuencia de cada operación |
| `protocol.rs`, `sim.rs` | Protocolo y programador simulado |
| `pl2303.rs`, `drvinstall.rs`, `status.rs` | Driver integrado, cambio de driver, detección |
| `chipdb.rs`, `builtin_chips.rs`, `chip_editor.rs` | Chips |
| `hexfile.rs`, `firmware.rs` | Intel HEX y firmware de la placa |
| `gui.rs`, `gui/wizard.rs`, `cli.rs` | Ventana, asistentes y CLI |
| `gui/inline_edit.rs`, `gui/code_editor.rs` | Edición en el visor y editor de código |
| `fusehelp.rs`, `gui/fuse_info.rs` | Textos de ayuda de los fusibles y su ventana |
| `main.rs`, `settings.rs`, `notes.rs`, `icon.rs` | Entrada, ajustes, textos e ícono |

## Reglas

- La lógica de operaciones va en `ops.rs`: ventana y CLI solo construyen un `Op` e implementan `Reporter`.
- Los voltajes se apagan aunque la operación falle.
- Todo cambio en `protocol.rs` exige el equivalente en `sim.rs`.
- Con `--json`, cada línea es un evento `progress`, `log` o `result`; la extensión depende de ellos.
- La ventana detecta el adaptador cada 2 s de forma pasiva; «listo» solo se activa cuando la placa responde.
