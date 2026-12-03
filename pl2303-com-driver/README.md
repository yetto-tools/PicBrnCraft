# PL2303 COM driver for Windows

Separate Windows driver project for Prolific PL2303 adapters (`VID_067B`,
`PID_2303` and `PID_2304`). PicBrnCraft is intentionally not modified by this
project.

## Goal

Bind to the physical PL2303 through the Windows USB stack and expose a normal
Windows serial port (`COMx`). Existing applications should then be able to use
the adapter through the standard Win32 serial API.

## Compatibility policy

- KMDF, PnP and power-management callbacks; no filter driver and no patching of
  Windows system binaries.
- Declarative INF installed through the Driver Store.
- No test mode, disabled Secure Boot, unsigned `.sys`, or replacement of
  `usbser.sys` in release builds.
- Test matrix must include Windows 10 and Windows 11, x64, Secure Boot and HVCI.
- Release packages require Microsoft signing. Attestation is for controlled
  testing; production distribution should go through HLK/WHCP.

## Current status

This branch contains the KMDF USB-device skeleton and hardware IDs only. It is
not yet a usable COM driver. The next implementation milestone is the serial
I/O surface: baud/line control, DTR/RTS, bulk reads/writes, cancellation,
surprise removal and COM-port registration.

## Build prerequisites

Install Visual Studio with Desktop development with C++ and the Windows Driver
Kit (WDK). Build from a WDK Developer Command Prompt with the matching Windows
SDK/WDK version. Do not install the current INF on a production machine until
the serial I/O implementation and signing pipeline are complete.
