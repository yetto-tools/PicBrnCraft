//! Explicaciones de los fusibles (palabras de configuración) para la persona usuaria:
//! qué afecta cada uno, para qué se usa y qué fallas o comportamientos puede causar.
//! Se reconocen por el nombre de la lista en chipdata.cid (en inglés o español).

pub struct FuseHelp {
    pub title: &'static str,
    pub what: &'static str,
    pub usage: &'static str,
    pub risks: &'static str,
}

const fn h(title: &'static str, what: &'static str, usage: &'static str, risks: &'static str) -> FuseHelp {
    FuseHelp { title, what, usage, risks }
}

/// Explicación de una lista de fusibles por su nombre ("WDT", "Oscillator", "MCLRE"...).
pub fn for_list(name: &str) -> Option<FuseHelp> {
    let n = name.to_uppercase();
    let has = |k: &[&str]| k.iter().any(|k| n.contains(k));
    // El orden importa: los nombres más específicos primero.
    let help = if has(&["CPD", "PROTECT EEP", "EEPROM PROTECT", "PROTECCIÓN EEPROM", "EEPROM TABLE"]) {
        h(
            t!("Protección de la EEPROM de datos", "Data EEPROM protection"),
            t!("Impide leer la EEPROM de datos desde un programador.", "Prevents a programmer from reading the data EEPROM."),
            t!("Proteger datos guardados (claves, calibraciones, contadores).", "Protect stored data (keys, calibrations, counters)."),
            t!(
                "Con la protección activa, «Leer» devuelve la EEPROM vacía o en ceros. Para quitarla hay que borrar el chip completo.",
                "With protection on, “Read” returns an empty or all-zero EEPROM. Removing it requires erasing the whole chip."
            ),
        )
    } else if has(&["CODE PROTECT", "PROTECCIÓN CÓDIGO", "ROM PROTECT", "CP"]) && !has(&["CPUDIV", "CCP"]) {
        h(
            t!("Protección de código", "Code protection"),
            t!("Impide leer la memoria de programa desde un programador.", "Prevents a programmer from reading program memory."),
            t!("Evitar que otros copien su programa una vez terminado el producto.", "Keep others from copying your program once the product is finished."),
            t!("Activa: «Leer» y «Verificar» ya no ven el programa real (salen ceros) y la verificación fallará. Solo se quita borrando el chip; en chips OTP (no Flash) es permanente. Actívela solo al final.", "On: “Read” and “Verify” no longer see the real program (zeros come out) and verification fails. Only erasing the chip removes it; on OTP (non-Flash) chips it is permanent. Turn it on only at the very end."),
        )
    } else if has(&["WDT", "WATCHDOG"]) && !has(&["POSTSCALE", "PS"]) {
        h(
            t!("Watchdog (perro guardián)", "Watchdog timer"),
            t!("Temporizador que reinicia el PIC si el programa no lo «alimenta» a tiempo.", "A timer that resets the PIC if the program does not “feed” it in time."),
            t!("Recuperarse solo de bloqueos o ruido eléctrico en equipos que no deben quedarse colgados.", "Self-recovery from lockups or electrical noise in devices that must not hang."),
            t!("Activo: el programa debe ejecutar CLRWDT periódicamente; si no, el PIC se reinicia solo cada pocos ms o segundos (parece que «se resetea sin razón»).", "On: the program must execute CLRWDT periodically; otherwise the PIC resets every few ms or seconds (it seems to “reset for no reason”)."),
        )
    } else if has(&["POSTSCALE"]) {
        h(
            t!("Divisor del watchdog", "Watchdog postscaler"),
            t!("Cuánto tarda el watchdog en reiniciar el PIC.", "How long the watchdog takes to reset the PIC."),
            t!("Ajustar el tiempo máximo entre CLRWDT.", "Set the maximum time between CLRWDT instructions."),
            t!(
                "Un valor muy corto reinicia el PIC si alguna rutina tarda más de lo previsto.",
                "A very short value resets the PIC if a routine takes longer than expected."
            ),
        )
    } else if has(&["PWRT", "POWERUP", "POWER-UP", "POWER UP"]) {
        h(
            t!("Temporizador de encendido (PWRT)", "Power-up timer (PWRT)"),
            t!(
                "Espera unos 64–72 ms al encender antes de arrancar el programa.",
                "Waits about 64–72 ms after power-up before starting the program."
            ),
            t!("Dar tiempo a que la alimentación y el oscilador se estabilicen.", "Give the supply and the oscillator time to settle."),
            t!(
                "Desactivado con fuentes lentas: arranques erráticos o el PIC no inicia bien. Activarlo casi nunca causa problemas.",
                "Off with slow supplies: erratic start-up or the PIC does not start properly. Turning it on almost never causes trouble."
            ),
        )
    } else if has(&["CLKOUTEN"]) {
        h(
            t!("Salida de reloj (CLKOUT)", "Clock output (CLKOUT)"),
            t!("Saca Fosc/4 por el pin CLKOUT/OSC2.", "Outputs Fosc/4 on the CLKOUT/OSC2 pin."),
            t!("Medir el reloj o dárselo a otro circuito.", "Measure the clock or feed it to another circuit."),
            t!("Activada: ese pin deja de servir como E/S.", "On: that pin can no longer be used as I/O."),
        )
    } else if has(&["BORV"]) {
        h(
            t!("Voltaje del brown-out", "Brown-out voltage"),
            t!(
                "A qué tensión reinicia el brown-out: LO (baja) o HI (alta).",
                "Voltage at which the brown-out resets: LO (low) or HI (high)."
            ),
            t!("Ajustar el umbral a la alimentación del circuito.", "Match the threshold to the circuit supply."),
            t!("HI con una fuente baja puede dejar el PIC reiniciándose.", "HI with a low supply may keep the PIC resetting."),
        )
    } else if has(&["MCLR"]) {
        h(
            t!("Pin MCLR (reset externo)", "MCLR pin (external reset)"),
            t!("Decide si el pin MCLR/VPP funciona como reset o como entrada normal.", "Decides whether the MCLR/VPP pin works as reset or as a normal input."),
            t!("Desactivarlo libera ese pin como entrada (RE3, RA5, GP3...) cuando faltan pines.", "Turning it off frees that pin as an input (RE3, RA5, GP3...) when you run out of pins."),
            t!("Desactivado y con oscilador interno, el programa arranca apenas recibe VDD; algunos programadores ya no logran entrar a modo programación (en el K150 hace falta VPP antes que VCC: secuencia Vpp1Vcc). Ese pin queda solo como entrada, nunca como salida.", "Off with the internal oscillator, the program starts as soon as VDD arrives; some programmers can no longer enter programming mode (on the K150 VPP must come before VCC: Vpp1Vcc sequence). That pin is input only, never output."),
        )
    } else if has(&["BOD", "BOR", "BROWN"]) {
        h(
            t!("Brown-out (caída de tensión)", "Brown-out (supply drop)"),
            t!("Reinicia el PIC si la alimentación baja de cierto voltaje.", "Resets the PIC if the supply drops below a certain voltage."),
            t!("Evitar que el PIC funcione mal con baterías bajas o fuentes inestables.", "Keep the PIC from misbehaving with low batteries or unstable supplies."),
            t!("Desactivado: con alimentación baja el PIC puede ejecutar instrucciones mal o corromper la EEPROM. Activado con un umbral alto: puede quedarse reiniciando si la fuente es justa.", "Off: with a low supply the PIC may execute instructions wrongly or corrupt the EEPROM. On with a high threshold: it may keep resetting if the supply is marginal."),
        )
    } else if has(&["LVP", "LOW VOLTAGE"]) {
        h(
            t!("Programación a bajo voltaje (LVP)", "Low-voltage programming (LVP)"),
            t!("Permite programar el PIC sin 13 V, usando el pin PGM.", "Allows programming the PIC without 13 V, using the PGM pin."),
            t!("Programadores de bajo voltaje. El K150 usa alto voltaje (VPP), así que no lo necesita.", "Low-voltage programmers. The K150 uses high voltage (VPP), so it does not need it."),
            t!("Activado: el pin PGM (RB3 o RB4) queda reservado; si el circuito lo pone en alto, el PIC entra en modo programación y «deja de funcionar». Recomendado: desactivado.", "On: the PGM pin (RB3 or RB4) is reserved; if the circuit drives it high, the PIC enters programming mode and “stops working”. Recommended: off."),
        )
    } else if has(&["DEBUG"]) {
        h(
            t!("Modo depuración (ICD)", "Debug mode (ICD)"),
            t!("Reserva los pines RB6/RB7 para un depurador en circuito.", "Reserves pins RB6/RB7 for an in-circuit debugger."),
            t!("Solo cuando se depura con ICD/PICkit.", "Only when debugging with ICD/PICkit."),
            t!("Activado sin depurador: el programa puede no correr o comportarse raro, y RB6/RB7 no se pueden usar. Para el producto final: desactivado.", "On without a debugger: the program may not run or may behave oddly, and RB6/RB7 cannot be used. For the final product: off."),
        )
    } else if has(&["IESO", "INEX", "INT/EXT", "SWITCH OVER"]) {
        h(
            t!("Arranque en dos velocidades (IESO)", "Two-speed start-up (IESO)"),
            t!(
                "Arranca con el oscilador interno mientras el cristal se estabiliza.",
                "Starts on the internal oscillator while the crystal settles."
            ),
            t!("Arrancar más rápido con cristal externo.", "Faster start-up with an external crystal."),
            t!(
                "Rara vez da problemas; desactívelo si necesita un tiempo de arranque exacto.",
                "Rarely causes trouble; turn it off if you need an exact start-up time."
            ),
        )
    } else if has(&["FCMEN", "FAIL", "CLOCK MON"]) {
        h(
            t!("Monitor de falla de reloj (FCMEN)", "Fail-safe clock monitor (FCMEN)"),
            t!("Si el oscilador externo falla, pasa al oscilador interno.", "If the external oscillator fails, switches to the internal one."),
            t!("Equipos que deben seguir funcionando aunque falle el cristal.", "Devices that must keep running even if the crystal fails."),
            t!("Activo: con el cristal dañado el PIC sigue a otra velocidad (los tiempos y la comunicación serie cambian) en vez de detenerse.", "On: with a damaged crystal the PIC keeps going at another speed (timing and serial communication change) instead of stopping."),
        )
    } else if has(&["BANDGAP"]) {
        h(
            t!("Calibración bandgap", "Bandgap calibration"),
            t!("Ajuste de fábrica del detector de tensión de referencia.", "Factory trim of the reference voltage detector."),
            t!(
                "Se conserva del chip original; no es una opción de diseño.",
                "It is kept from the original chip; it is not a design option."
            ),
            t!(
                "Cambiarla altera el brown-out y la referencia interna. Copie siempre el valor que traía el chip.",
                "Changing it alters the brown-out and the internal reference. Always copy the value the chip came with."
            ),
        )
    } else if has(&["WRT", "WRITE PROTECT", "TABLE WRITE"]) {
        h(
            t!("Protección de escritura de la memoria", "Memory write protection"),
            t!(
                "Impide que el propio programa escriba en ciertas zonas de su memoria.",
                "Prevents the program itself from writing to certain areas of its memory."
            ),
            t!("Proteger un bootloader o tablas fijas.", "Protect a bootloader or fixed tables."),
            t!(
                "Activa: el programa no podrá guardar datos en esa zona (las escrituras se ignoran).",
                "On: the program cannot store data in that area (writes are ignored)."
            ),
        )
    } else if has(&["PLL", "CPUDIV", "PPLDIV"]) {
        h(
            t!("Reloj y PLL", "Clock and PLL"),
            t!(
                "Multiplica o divide la frecuencia del oscilador para la CPU o el USB.",
                "Multiplies or divides the oscillator frequency for the CPU or USB."
            ),
            t!("Llegar a 48 MHz para USB o elegir la velocidad de la CPU.", "Reach 48 MHz for USB or choose the CPU speed."),
            t!(
                "Un valor equivocado cambia la velocidad del programa: retardos, PWM y comunicación serie quedan mal, o el USB no enumera.",
                "A wrong value changes the program speed: delays, PWM and serial communication come out wrong, or USB does not enumerate."
            ),
        )
    } else if has(&["OSC", "OSCILADOR", "OSCILLATOR", "FOSC"]) {
        h(
            t!("Oscilador", "Oscillator"),
            t!("Qué reloj usa el PIC y cómo se conectan los pines OSC1/OSC2.", "Which clock the PIC uses and how pins OSC1/OSC2 are wired."),
            t!("Cristal (XT, HS, LP), oscilador interno (INTRC/INTOSC), red RC o reloj externo (EC).", "Crystal (XT, HS, LP), internal oscillator (INTRC/INTOSC), RC network or external clock (EC)."),
            t!("Si no coincide con el circuito, el PIC no arranca o va a otra velocidad. Con cristal (HS/XT/LP) hace falta el cristal y sus condensadores; con interno, OSC1/OSC2 quedan libres.", "If it does not match the circuit, the PIC does not start or runs at another speed. Crystal modes (HS/XT/LP) need the crystal and its capacitors; with the internal one, OSC1/OSC2 are free."),
        )
    } else if has(&["VREGEN"]) {
        h(
            t!("Regulador USB", "USB regulator"),
            t!("Activa el regulador interno de 3,3 V para el USB.", "Enables the internal 3.3 V regulator for USB."),
            t!("Chips con USB alimentados a 5 V.", "USB chips powered at 5 V."),
            t!(
                "Desactivado: el USB no funciona salvo que tenga 3,3 V externos en VUSB.",
                "Off: USB does not work unless you supply 3.3 V on VUSB."
            ),
        )
    } else if has(&["XINST"]) {
        h(
            t!("Juego de instrucciones extendido", "Extended instruction set"),
            t!("Activa instrucciones extra de los 18F.", "Enables extra 18F instructions."),
            t!("Solo con compiladores que lo usan.", "Only with compilers that use it."),
            t!(
                "Activado con un programa que no lo espera: el código falla de forma rara. Casi siempre: desactivado.",
                "On with a program that does not expect it: the code fails in strange ways. Almost always: off."
            ),
        )
    } else if has(&["STACK", "STVR"]) {
        h(
            t!("Reinicio por desbordamiento de pila", "Stack overflow reset"),
            t!("Reinicia el PIC si la pila se llena o se vacía de más.", "Resets the PIC on stack overflow or underflow."),
            t!("Detectar errores de llamadas anidadas.", "Catch nested-call errors."),
            t!(
                "Desactivado: un desborde hace que el programa salte a cualquier lado.",
                "Off: an overflow makes the program jump anywhere."
            ),
        )
    } else if has(&["PBADEN"]) {
        h(
            t!("Puerto B analógico al inicio", "Port B analog at start-up"),
            t!("Si RB0–RB4 arrancan como entradas analógicas o digitales.", "Whether RB0–RB4 start as analog or digital inputs."),
            t!("Ahorrar configurar ADCON1 al arrancar.", "Saves configuring ADCON1 at start-up."),
            t!(
                "Analógico: leer esos pines como digitales devuelve 0 hasta configurarlos.",
                "Analog: reading those pins as digital returns 0 until they are configured."
            ),
        )
    } else if has(&["MX", "MUX"]) {
        h(
            t!("Pin del módulo CCP", "CCP module pin"),
            t!("En qué pin sale el CCP2/PWM.", "Which pin carries CCP2/PWM."),
            t!("Elegir el pin según el diseño del circuito.", "Choose the pin to suit the circuit."),
            t!("Equivocado: el PWM o la captura salen por otro pin.", "Wrong: PWM or capture come out on another pin."),
        )
    } else if has(&["BOOT"]) {
        h(
            t!("Zona de arranque (boot)", "Boot block"),
            t!("Protección de la zona de arranque del programa.", "Protection of the program's boot block."),
            t!("Proteger un bootloader.", "Protect a bootloader."),
            t!(
                "Protegida: no se puede leer o reescribir esa zona sin borrar el chip.",
                "Protected: that area cannot be read or rewritten without erasing the chip."
            ),
        )
    } else if has(&["LPT1OSC"]) {
        h(
            t!("Oscilador del Timer1", "Timer1 oscillator"),
            t!("Consumo del oscilador del Timer1 (32 kHz).", "Power draw of the Timer1 oscillator (32 kHz)."),
            t!("Bajo consumo en relojes de tiempo real.", "Low power for real-time clocks."),
            t!("Bajo consumo: más sensible al ruido en el cristal de 32 kHz.", "Low power: more sensitive to noise on the 32 kHz crystal."),
        )
    } else {
        return None;
    };
    Some(help)
}

/// Aviso para una opción concreta que suele causar problemas (o `None`).
pub fn option_warning(list: &str, option: &str) -> Option<&'static str> {
    let l = list.to_uppercase();
    let o = option.to_uppercase();
    let off = o.contains("DISABLED") || o.contains("DESACTIVAD") || o.contains("OFF");
    // "Desactivado" contiene "activad": primero se descarta lo apagado.
    let on = !off && (o.contains("ENABLED") || o.contains("ACTIVAD") || o.contains("ON"));
    if l.contains("MCLR") && off {
        return Some(t!("MCLR desactivado: con oscilador interno el chip arranca solo y puede costar volver a programarlo (en el K150 use la secuencia Vpp1Vcc).", "MCLR off: with the internal oscillator the chip starts by itself and may be hard to reprogram (on the K150 use the Vpp1Vcc sequence)."));
    }
    if (l.contains("LVP") || l.contains("LOW VOLTAGE")) && on {
        return Some(t!(
            "LVP activo: el pin PGM queda reservado; si se pone en alto el PIC entra en modo programación.",
            "LVP on: the PGM pin is reserved; if driven high the PIC enters programming mode."
        ));
    }
    if (l.contains("CODE PROTECT") || l.contains("PROTECCIÓN") || l.contains("PROTECT") || l == "CP" || l == "CPD") && on {
        return Some(t!(
            "Protección activa: no podrá leer ni verificar el chip; solo se quita borrándolo (en OTP es permanente).",
            "Protection on: you will not be able to read or verify the chip; only erasing removes it (permanent on OTP)."
        ));
    }
    if (l.contains("WDT") || l.contains("WATCHDOG")) && !l.contains("POSTSCALE") && on {
        return Some(t!(
            "Watchdog activo: el programa debe usar CLRWDT o el PIC se reiniciará solo.",
            "Watchdog on: the program must use CLRWDT or the PIC will reset by itself."
        ));
    }
    if l.contains("DEBUG") && on {
        return Some(t!(
            "DEBUG activo: RB6/RB7 quedan para el depurador; sin ICD el programa puede no correr.",
            "DEBUG on: RB6/RB7 are taken by the debugger; without ICD the program may not run."
        ));
    }
    if l.contains("XINST") && on {
        return Some(t!(
            "Juego extendido activo: la mayoría de los programas compilados no lo esperan.",
            "Extended set on: most compiled programs do not expect it."
        ));
    }
    if l.contains("OSC") || l.contains("FOSC") {
        // EXTCLK contiene "XT": el reloj externo se mira antes que los cristales.
        if o.contains("EXTCLK") || (o.contains("EC") && !o.contains("SEC")) {
            return Some(t!("Necesita una señal de reloj externa en OSC1/CLKIN.", "Needs an external clock signal on OSC1/CLKIN."));
        }
        if o.contains("HS") || o.starts_with("XT") || o.contains(" XT") || o.starts_with("LP") || o.contains(" LP") {
            return Some(t!(
                "Necesita un cristal o resonador en OSC1/OSC2; sin él el PIC no arranca.",
                "Needs a crystal or resonator on OSC1/OSC2; without it the PIC does not start."
            ));
        }
        if o.starts_with("RC") || o.contains("EXTRC") || o.starts_with("ER") {
            return Some(t!(
                "Necesita una resistencia (y condensador) en OSC1; la frecuencia varía con la temperatura.",
                "Needs a resistor (and capacitor) on OSC1; the frequency drifts with temperature."
            ));
        }
    }
    None
}

/// Qué significa una opción concreta (sobre todo los modos de oscilador: RCCLK, IRCIO, EXTCLK...).
pub fn option_meaning(list: &str, option: &str) -> Option<&'static str> {
    let l = list.to_uppercase();
    let o = option.to_uppercase();
    if l.contains("OSC") || l.contains("FOSC") {
        let io = o.contains("IO") && !o.contains("CLKOUT");
        let clk = o.contains("CLK") && !o.starts_with("EXTCLK") && o != "EC";
        if o.contains("PLL") {
            return Some(t!(
                "Cristal HS con el PLL que multiplica la frecuencia (×4 o la que diga el chip).",
                "HS crystal with the PLL multiplying the frequency (×4 or whatever the chip states)."
            ));
        }
        if o.contains("INTRC") || o.contains("IRC") || o.contains("INTOSC") || o.contains("INTIO") || o.starts_with("INT") {
            return Some(if io {
                t!(
                    "Oscilador interno (normalmente 4 MHz); OSC1 y OSC2 quedan libres como pines de E/S.",
                    "Internal oscillator (usually 4 MHz); OSC1 and OSC2 are free as I/O pins."
                )
            } else if clk {
                t!(
                    "Oscilador interno; OSC1 queda como E/S y OSC2 saca la señal CLKOUT (Fosc/4).",
                    "Internal oscillator; OSC1 is I/O and OSC2 outputs CLKOUT (Fosc/4)."
                )
            } else {
                t!("Oscilador interno del PIC: no hace falta cristal.", "The PIC's internal oscillator: no crystal needed.")
            });
        }
        if o.contains("RC") || o.starts_with("ER") {
            return Some(if io {
                t!(
                    "Red RC externa (resistencia, y condensador si el chip lo pide) en OSC1; OSC2 queda como E/S.",
                    "External RC network (resistor, plus capacitor if the chip asks) on OSC1; OSC2 is I/O."
                )
            } else {
                t!(
                    "Red RC externa en OSC1; OSC2 saca la señal CLKOUT (Fosc/4).",
                    "External RC network on OSC1; OSC2 outputs CLKOUT (Fosc/4)."
                )
            });
        }
        if o.contains("EXTCLK") || o.starts_with("EC") {
            return Some(t!(
                "Reloj externo ya hecho (oscilador, otro micro) en OSC1/CLKIN; OSC2 queda como E/S o CLKOUT según el chip.",
                "Ready-made external clock (oscillator, another micro) on OSC1/CLKIN; OSC2 is I/O or CLKOUT depending on the chip."
            ));
        }
        if o.starts_with("HS") {
            return Some(t!(
                "Cristal o resonador de alta velocidad: más de 4 MHz (hasta 20 MHz en la mayoría).",
                "High-speed crystal or resonator: above 4 MHz (up to 20 MHz on most)."
            ));
        }
        if o.starts_with("XT") {
            return Some(t!("Cristal o resonador de 200 kHz a 4 MHz.", "Crystal or resonator from 200 kHz to 4 MHz."));
        }
        if o.starts_with("LP") {
            return Some(t!(
                "Cristal de bajo consumo, típicamente 32,768 kHz (relojes).",
                "Low-power crystal, typically 32.768 kHz (clocks)."
            ));
        }
    }
    if l.contains("BOD") || l.contains("BOR") || l.contains("BROWN") {
        if o.contains("SBODEN") && !o.contains("SBODENOFF") || o.contains("SBOREN") {
            return Some(t!(
                "El programa decide con el bit SBOREN/SBODEN del registro PCON.",
                "The program decides with the SBOREN/SBODEN bit of the PCON register."
            ));
        }
        if o.contains("RUN") || o.contains("MARCHA") {
            return Some(t!(
                "Activo mientras el PIC funciona; apagado en SLEEP (ahorra energía).",
                "On while the PIC runs; off in SLEEP (saves power)."
            ));
        }
    }
    None
}

/// Recomendación práctica para cada tipo de fusible (o `None`).
pub fn recommendation(list: &str) -> Option<&'static str> {
    let l = list.to_uppercase();
    let has = |k: &[&str]| k.iter().any(|k| l.contains(k));
    Some(if has(&["CPD", "PROTECT EEP", "EEPROM PROTECT", "PROTECCIÓN EEPROM"]) {
        t!(
            "Desactivada mientras desarrolla; actívela solo en la versión final si quiere ocultar los datos.",
            "Off while developing; turn it on only in the final version if you want to hide the data."
        )
    } else if has(&["CODE PROTECT", "PROTECCIÓN CÓDIGO", "ROM PROTECT"]) {
        t!(
            "Desactivada mientras desarrolla (si no, no podrá verificar). Actívela solo al grabar la versión final.",
            "Off while developing (otherwise you cannot verify). Turn it on only when writing the final version."
        )
    } else if has(&["WDT", "WATCHDOG"]) && !has(&["POSTSCALE"]) {
        t!("Desactivado, salvo que su programa use CLRWDT a propósito.", "Off, unless your program uses CLRWDT on purpose.")
    } else if has(&["PWRT", "POWERUP", "POWER-UP", "POWER UP"]) {
        t!("Activado: da un arranque más estable y casi no tiene contras.", "On: gives a more stable start-up and has almost no downsides.")
    } else if has(&["MCLR"]) {
        t!(
            "Activado (pin como reset) salvo que necesite ese pin; con MCLR activado el chip siempre se puede reprogramar.",
            "On (pin as reset) unless you need that pin; with MCLR on the chip can always be reprogrammed."
        )
    } else if has(&["BOD", "BOR", "BROWN"]) {
        t!(
            "Activado con un umbral acorde a su alimentación (por ejemplo 4 V con 5 V).",
            "On with a threshold that suits your supply (for example 4 V on 5 V)."
        )
    } else if has(&["LVP", "LOW VOLTAGE"]) {
        t!(
            "Desactivado: el K150 programa con alto voltaje y así el pin PGM queda libre.",
            "Off: the K150 programs with high voltage, which leaves the PGM pin free."
        )
    } else if has(&["DEBUG"]) {
        t!("Desactivado, salvo que depure con un ICD/PICkit.", "Off, unless you debug with an ICD/PICkit.")
    } else if has(&["BANDGAP"]) {
        t!("No lo cambie: conserve el valor de fábrica del chip.", "Do not change it: keep the chip's factory value.")
    } else if has(&["XINST"]) {
        t!("Desactivado.", "Off.")
    } else if has(&["OSC", "FOSC", "OSCILADOR", "OSCILLATOR"]) {
        t!("Elija según su circuito: interno (INTRC/INTOSC) si no tiene cristal; HS para cristales de más de 4 MHz; XT para 4 MHz o menos.", "Choose to suit your circuit: internal (INTRC/INTOSC) if there is no crystal; HS for crystals above 4 MHz; XT for 4 MHz or less.")
    } else {
        return None;
    })
}

/// Texto completo para un tooltip.
pub fn tooltip(list: &str) -> String {
    match for_list(list) {
        Some(h) => {
            tf!(
                "{}\n\nQué afecta: {}\nPara qué se usa: {}\nCuidado: {}\n\nClic en ℹ para ver más.",
                "{}\n\nWhat it affects: {}\nWhat it is used for: {}\nCareful: {}\n\nClick ℹ for more.",
                h.title,
                h.what,
                h.usage,
                h.risks
            )
        }
        None => tf!(
            "{list}\n\nSin explicación guardada para este fusible: consulte la hoja de datos del chip.",
            "{list}\n\nNo stored explanation for this fuse: see the chip datasheet.",
            list = list
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_common_fuses() {
        for n in
            ["WDT", "PWRTE", "MCLRE", "BODEN", "Code Protect", "CPD", "LVP", "DEBUG", "Oscillator", "Fail Clock Mon", "InEx Switch Over"]
        {
            assert!(for_list(n).is_some(), "{n}");
        }
        assert_eq!(for_list("CPD").unwrap().title, "Protección de la EEPROM de datos");
        assert!(option_warning("MCLRE", "Disabled").is_some());
        assert!(option_warning("MCLRE", "Enabled").is_none());
        assert!(option_warning("LVP", "Enabled").is_some());
        assert!(option_warning("LVP", "Desactivado").is_none());
        assert!(option_warning("LVP", "Activado").is_some());
        assert!(option_warning("WDT", "Disabled").is_none());
        assert!(option_warning("Oscillator", "HS").is_some());
        assert!(option_warning("Oscillator", "INTRC_IO").is_none());
        // Los 8 modos de la 16F628A tienen explicación.
        for o in ["RCCLK", "RCIO", "IRCCLK", "IRCIO", "EXTCLK", "LP", "XT", "HS", "ERCLK", "ERIO", "EXTRC_CLKOUT", "INTRC_IO", "EC"] {
            assert!(option_meaning("Oscillator", o).is_some(), "{o}");
        }
        assert!(option_meaning("Oscillator", "IRCIO").unwrap().contains("libres"));
        assert!(option_meaning("Oscillator", "RCCLK").unwrap().contains("CLKOUT"));
        assert!(option_warning("Oscillator", "EXTCLK").unwrap().contains("reloj externa"));
        assert!(option_warning("Oscillator", "XT").unwrap().contains("cristal"));
    }
}
