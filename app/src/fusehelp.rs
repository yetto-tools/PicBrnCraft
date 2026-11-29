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
            "Protección de la EEPROM de datos",
            "Impide leer la EEPROM de datos desde un programador.",
            "Proteger datos guardados (claves, calibraciones, contadores).",
            "Con la protección activa, «Leer» devuelve la EEPROM vacía o en ceros. Para quitarla hay que borrar el chip completo.",
        )
    } else if has(&["CODE PROTECT", "PROTECCIÓN CÓDIGO", "ROM PROTECT", "CP"]) && !has(&["CPUDIV", "CCP"]) {
        h(
            "Protección de código",
            "Impide leer la memoria de programa desde un programador.",
            "Evitar que otros copien su programa una vez terminado el producto.",
            "Activa: «Leer» y «Verificar» ya no ven el programa real (salen ceros) y la verificación fallará. Solo se quita borrando el chip; en chips OTP (no Flash) es permanente. Actívela solo al final.",
        )
    } else if has(&["WDT", "WATCHDOG"]) && !has(&["POSTSCALE", "PS"]) {
        h(
            "Watchdog (perro guardián)",
            "Temporizador que reinicia el PIC si el programa no lo «alimenta» a tiempo.",
            "Recuperarse solo de bloqueos o ruido eléctrico en equipos que no deben quedarse colgados.",
            "Activo: el programa debe ejecutar CLRWDT periódicamente; si no, el PIC se reinicia solo cada pocos ms o segundos (parece que «se resetea sin razón»).",
        )
    } else if has(&["POSTSCALE"]) {
        h(
            "Divisor del watchdog",
            "Cuánto tarda el watchdog en reiniciar el PIC.",
            "Ajustar el tiempo máximo entre CLRWDT.",
            "Un valor muy corto reinicia el PIC si alguna rutina tarda más de lo previsto.",
        )
    } else if has(&["PWRT", "POWERUP", "POWER-UP", "POWER UP"]) {
        h(
            "Temporizador de encendido (PWRT)",
            "Espera unos 64–72 ms al encender antes de arrancar el programa.",
            "Dar tiempo a que la alimentación y el oscilador se estabilicen.",
            "Desactivado con fuentes lentas: arranques erráticos o el PIC no inicia bien. Activarlo casi nunca causa problemas.",
        )
    } else if has(&["MCLR"]) {
        h(
            "Pin MCLR (reset externo)",
            "Decide si el pin MCLR/VPP funciona como reset o como entrada normal.",
            "Desactivarlo libera ese pin como entrada (RE3, RA5, GP3...) cuando faltan pines.",
            "Desactivado y con oscilador interno, el programa arranca apenas recibe VDD; algunos programadores ya no logran entrar a modo programación (en el K150 hace falta VPP antes que VCC: secuencia Vpp1Vcc). Ese pin queda solo como entrada, nunca como salida.",
        )
    } else if has(&["BOD", "BOR", "BROWN"]) {
        h(
            "Brown-out (caída de tensión)",
            "Reinicia el PIC si la alimentación baja de cierto voltaje.",
            "Evitar que el PIC funcione mal con baterías bajas o fuentes inestables.",
            "Desactivado: con alimentación baja el PIC puede ejecutar instrucciones mal o corromper la EEPROM. Activado con un umbral alto: puede quedarse reiniciando si la fuente es justa.",
        )
    } else if has(&["LVP", "LOW VOLTAGE"]) {
        h(
            "Programación a bajo voltaje (LVP)",
            "Permite programar el PIC sin 13 V, usando el pin PGM.",
            "Programadores de bajo voltaje. El K150 usa alto voltaje (VPP), así que no lo necesita.",
            "Activado: el pin PGM (RB3 o RB4) queda reservado; si el circuito lo pone en alto, el PIC entra en modo programación y «deja de funcionar». Recomendado: desactivado.",
        )
    } else if has(&["DEBUG"]) {
        h(
            "Modo depuración (ICD)",
            "Reserva los pines RB6/RB7 para un depurador en circuito.",
            "Solo cuando se depura con ICD/PICkit.",
            "Activado sin depurador: el programa puede no correr o comportarse raro, y RB6/RB7 no se pueden usar. Para el producto final: desactivado.",
        )
    } else if has(&["IESO", "INEX", "INT/EXT", "SWITCH OVER"]) {
        h(
            "Arranque en dos velocidades (IESO)",
            "Arranca con el oscilador interno mientras el cristal se estabiliza.",
            "Arrancar más rápido con cristal externo.",
            "Rara vez da problemas; desactívelo si necesita un tiempo de arranque exacto.",
        )
    } else if has(&["FCMEN", "FAIL", "CLOCK MON"]) {
        h(
            "Monitor de falla de reloj (FCMEN)",
            "Si el oscilador externo falla, pasa al oscilador interno.",
            "Equipos que deben seguir funcionando aunque falle el cristal.",
            "Activo: con el cristal dañado el PIC sigue a otra velocidad (los tiempos y la comunicación serie cambian) en vez de detenerse.",
        )
    } else if has(&["BANDGAP"]) {
        h(
            "Calibración bandgap",
            "Ajuste de fábrica del detector de tensión de referencia.",
            "Se conserva del chip original; no es una opción de diseño.",
            "Cambiarla altera el brown-out y la referencia interna. Copie siempre el valor que traía el chip.",
        )
    } else if has(&["WRT", "WRITE PROTECT", "TABLE WRITE"]) {
        h(
            "Protección de escritura de la memoria",
            "Impide que el propio programa escriba en ciertas zonas de su memoria.",
            "Proteger un bootloader o tablas fijas.",
            "Activa: el programa no podrá guardar datos en esa zona (las escrituras se ignoran).",
        )
    } else if has(&["PLL", "CPUDIV", "PPLDIV"]) {
        h(
            "Reloj y PLL",
            "Multiplica o divide la frecuencia del oscilador para la CPU o el USB.",
            "Llegar a 48 MHz para USB o elegir la velocidad de la CPU.",
            "Un valor equivocado cambia la velocidad del programa: retardos, PWM y comunicación serie quedan mal, o el USB no enumera.",
        )
    } else if has(&["OSC", "OSCILADOR", "OSCILLATOR", "FOSC"]) {
        h(
            "Oscilador",
            "Qué reloj usa el PIC y cómo se conectan los pines OSC1/OSC2.",
            "Cristal (XT, HS, LP), oscilador interno (INTRC/INTOSC), red RC o reloj externo (EC).",
            "Si no coincide con el circuito, el PIC no arranca o va a otra velocidad. Con cristal (HS/XT/LP) hace falta el cristal y sus condensadores; con interno, OSC1/OSC2 quedan libres.",
        )
    } else if has(&["VREGEN"]) {
        h(
            "Regulador USB",
            "Activa el regulador interno de 3,3 V para el USB.",
            "Chips con USB alimentados a 5 V.",
            "Desactivado: el USB no funciona salvo que tenga 3,3 V externos en VUSB.",
        )
    } else if has(&["XINST"]) {
        h(
            "Juego de instrucciones extendido",
            "Activa instrucciones extra de los 18F.",
            "Solo con compiladores que lo usan.",
            "Activado con un programa que no lo espera: el código falla de forma rara. Casi siempre: desactivado.",
        )
    } else if has(&["STACK", "STVR"]) {
        h(
            "Reinicio por desbordamiento de pila",
            "Reinicia el PIC si la pila se llena o se vacía de más.",
            "Detectar errores de llamadas anidadas.",
            "Desactivado: un desborde hace que el programa salte a cualquier lado.",
        )
    } else if has(&["PBADEN"]) {
        h(
            "Puerto B analógico al inicio",
            "Si RB0–RB4 arrancan como entradas analógicas o digitales.",
            "Ahorrar configurar ADCON1 al arrancar.",
            "Analógico: leer esos pines como digitales devuelve 0 hasta configurarlos.",
        )
    } else if has(&["MX", "MUX"]) {
        h(
            "Pin del módulo CCP",
            "En qué pin sale el CCP2/PWM.",
            "Elegir el pin según el diseño del circuito.",
            "Equivocado: el PWM o la captura salen por otro pin.",
        )
    } else if has(&["BOOT"]) {
        h(
            "Zona de arranque (boot)",
            "Protección de la zona de arranque del programa.",
            "Proteger un bootloader.",
            "Protegida: no se puede leer o reescribir esa zona sin borrar el chip.",
        )
    } else if has(&["LPT1OSC"]) {
        h(
            "Oscilador del Timer1",
            "Consumo del oscilador del Timer1 (32 kHz).",
            "Bajo consumo en relojes de tiempo real.",
            "Bajo consumo: más sensible al ruido en el cristal de 32 kHz.",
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
        return Some("MCLR desactivado: con oscilador interno el chip arranca solo y puede costar volver a programarlo (en el K150 use la secuencia Vpp1Vcc).");
    }
    if (l.contains("LVP") || l.contains("LOW VOLTAGE")) && on {
        return Some("LVP activo: el pin PGM queda reservado; si se pone en alto el PIC entra en modo programación.");
    }
    if (l.contains("CODE PROTECT") || l.contains("PROTECCIÓN") || l.contains("PROTECT") || l == "CP" || l == "CPD") && on {
        return Some("Protección activa: no podrá leer ni verificar el chip; solo se quita borrándolo (en OTP es permanente).");
    }
    if (l.contains("WDT") || l.contains("WATCHDOG")) && !l.contains("POSTSCALE") && on {
        return Some("Watchdog activo: el programa debe usar CLRWDT o el PIC se reiniciará solo.");
    }
    if l.contains("DEBUG") && on {
        return Some("DEBUG activo: RB6/RB7 quedan para el depurador; sin ICD el programa puede no correr.");
    }
    if l.contains("XINST") && on {
        return Some("Juego extendido activo: la mayoría de los programas compilados no lo esperan.");
    }
    if l.contains("OSC") || l.contains("FOSC") {
        // EXTCLK contiene "XT": el reloj externo se mira antes que los cristales.
        if o.contains("EXTCLK") || (o.contains("EC") && !o.contains("SEC")) {
            return Some("Necesita una señal de reloj externa en OSC1/CLKIN.");
        }
        if o.contains("HS") || o.starts_with("XT") || o.contains(" XT") || o.starts_with("LP") || o.contains(" LP") {
            return Some("Necesita un cristal o resonador en OSC1/OSC2; sin él el PIC no arranca.");
        }
        if o.starts_with("RC") || o.contains("EXTRC") || o.starts_with("ER") {
            return Some("Necesita una resistencia (y condensador) en OSC1; la frecuencia varía con la temperatura.");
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
            return Some("Cristal HS con el PLL que multiplica la frecuencia (×4 o la que diga el chip).");
        }
        if o.contains("INTRC") || o.contains("IRC") || o.contains("INTOSC") || o.contains("INTIO") || o.starts_with("INT") {
            return Some(if io {
                "Oscilador interno (normalmente 4 MHz); OSC1 y OSC2 quedan libres como pines de E/S."
            } else if clk {
                "Oscilador interno; OSC1 queda como E/S y OSC2 saca la señal CLKOUT (Fosc/4)."
            } else {
                "Oscilador interno del PIC: no hace falta cristal."
            });
        }
        if o.contains("RC") || o.starts_with("ER") {
            return Some(if io {
                "Red RC externa (resistencia, y condensador si el chip lo pide) en OSC1; OSC2 queda como E/S."
            } else {
                "Red RC externa en OSC1; OSC2 saca la señal CLKOUT (Fosc/4)."
            });
        }
        if o.contains("EXTCLK") || o.starts_with("EC") {
            return Some("Reloj externo ya hecho (oscilador, otro micro) en OSC1/CLKIN; OSC2 queda como E/S o CLKOUT según el chip.");
        }
        if o.starts_with("HS") {
            return Some("Cristal o resonador de alta velocidad: más de 4 MHz (hasta 20 MHz en la mayoría).");
        }
        if o.starts_with("XT") {
            return Some("Cristal o resonador de 200 kHz a 4 MHz.");
        }
        if o.starts_with("LP") {
            return Some("Cristal de bajo consumo, típicamente 32,768 kHz (relojes).");
        }
    }
    if l.contains("BOD") || l.contains("BOR") || l.contains("BROWN") {
        if o.contains("SBODEN") && !o.contains("SBODENOFF") || o.contains("SBOREN") {
            return Some("El programa decide con el bit SBOREN/SBODEN del registro PCON.");
        }
        if o.contains("RUN") || o.contains("MARCHA") {
            return Some("Activo mientras el PIC funciona; apagado en SLEEP (ahorra energía).");
        }
    }
    None
}

/// Recomendación práctica para cada tipo de fusible (o `None`).
pub fn recommendation(list: &str) -> Option<&'static str> {
    let l = list.to_uppercase();
    let has = |k: &[&str]| k.iter().any(|k| l.contains(k));
    Some(if has(&["CPD", "PROTECT EEP", "EEPROM PROTECT", "PROTECCIÓN EEPROM"]) {
        "Desactivada mientras desarrolla; actívela solo en la versión final si quiere ocultar los datos."
    } else if has(&["CODE PROTECT", "PROTECCIÓN CÓDIGO", "ROM PROTECT"]) {
        "Desactivada mientras desarrolla (si no, no podrá verificar). Actívela solo al grabar la versión final."
    } else if has(&["WDT", "WATCHDOG"]) && !has(&["POSTSCALE"]) {
        "Desactivado, salvo que su programa use CLRWDT a propósito."
    } else if has(&["PWRT", "POWERUP", "POWER-UP", "POWER UP"]) {
        "Activado: da un arranque más estable y casi no tiene contras."
    } else if has(&["MCLR"]) {
        "Activado (pin como reset) salvo que necesite ese pin; con MCLR activado el chip siempre se puede reprogramar."
    } else if has(&["BOD", "BOR", "BROWN"]) {
        "Activado con un umbral acorde a su alimentación (por ejemplo 4 V con 5 V)."
    } else if has(&["LVP", "LOW VOLTAGE"]) {
        "Desactivado: el K150 programa con alto voltaje y así el pin PGM queda libre."
    } else if has(&["DEBUG"]) {
        "Desactivado, salvo que depure con un ICD/PICkit."
    } else if has(&["BANDGAP"]) {
        "No lo cambie: conserve el valor de fábrica del chip."
    } else if has(&["XINST"]) {
        "Desactivado."
    } else if has(&["OSC", "FOSC", "OSCILADOR", "OSCILLATOR"]) {
        "Elija según su circuito: interno (INTRC/INTOSC) si no tiene cristal; HS para cristales de más de 4 MHz; XT para 4 MHz o menos."
    } else {
        return None;
    })
}

/// Texto completo para un tooltip.
pub fn tooltip(list: &str) -> String {
    match for_list(list) {
        Some(h) => {
            format!("{}\n\nQué afecta: {}\nPara qué se usa: {}\nCuidado: {}\n\nClic en ℹ para ver más.", h.title, h.what, h.usage, h.risks)
        }
        None => format!("{list}\n\nSin explicación guardada para este fusible: consulte la hoja de datos del chip."),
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
