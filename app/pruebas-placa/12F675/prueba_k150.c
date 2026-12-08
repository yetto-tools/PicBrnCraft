// Prueba en la placa para el 12F675: comprueba lo que grabó el K150 (EEPROM, fusibles y OSCCAL) y deja el
// resultado en la propia EEPROM, para leerlo después con PicBrnCraft.
//
// Montaje: LED + 330 ohm de GP0 (pata 7) a GND y otro de GP1 (pata 6) a GND; 5 V en la pata 1 y GND en la 8.
//
// LEDs:
//   OK:    GP1 encendido fijo; GP0 parpadea tantas veces como arranques lleva (hasta 9), pausa, y luego
//          late a 1 Hz (60 parpadeos por minuto si la OSCCAL es buena).
//   Error: GP1 parpadea rápido el código (2, 3 o 4 veces), pausa y repite; GP0 apagado.
//   Nada:  no arrancó. La OSCCAL de 0x3FF no es un RETLW (el chip se reinicia sin fin) o los fusibles del
//          oscilador no son INTRCIO.
//
// EEPROM (lo que se lee con el K150 después de encenderlo en el circuito):
//   0x00-0x7A  patrón (i*37 + 11) & 0xFF que trae el HEX; el programa lo comprueba
//   0x7B       STATUS al arrancar (bit 4 = /TO: 0 si fue un reinicio por WDT)
//   0x7C       OSCCAL que cargó el programa desde 0x3FF (la de fábrica de este chip: 3C)
//   0x7D       resultado: A0 = OK, E2 = el patrón no coincide, E3 = no se pudo escribir el contador,
//              E4 = reinicio por WDT (el fusible WDTE no quedó en OFF)
//   0x7E       contador de arranques (el HEX lo trae en 00)
//   0x7F       primera dirección del patrón que no coincidió (FF si ninguna)
#include <xc.h>
#include <stdint.h>
#define _XTAL_FREQ 4000000UL

// Fusibles: 3184 con BandGap 11 (BODEN apagado para que se distinga del 31C4 anterior).
#pragma config FOSC  = INTRCIO
#pragma config WDTE  = OFF
#pragma config PWRTE = ON
#pragma config MCLRE = OFF
#pragma config BOREN = OFF
#pragma config CP    = OFF
#pragma config CPD   = OFF

// Sin psect osccal: el HEX no trae 0x3FF y el K150 tiene que conservar la calibración del chip.

__EEPROM_DATA(0x0B, 0x30, 0x55, 0x7A, 0x9F, 0xC4, 0xE9, 0x0E);
__EEPROM_DATA(0x33, 0x58, 0x7D, 0xA2, 0xC7, 0xEC, 0x11, 0x36);
__EEPROM_DATA(0x5B, 0x80, 0xA5, 0xCA, 0xEF, 0x14, 0x39, 0x5E);
__EEPROM_DATA(0x83, 0xA8, 0xCD, 0xF2, 0x17, 0x3C, 0x61, 0x86);
__EEPROM_DATA(0xAB, 0xD0, 0xF5, 0x1A, 0x3F, 0x64, 0x89, 0xAE);
__EEPROM_DATA(0xD3, 0xF8, 0x1D, 0x42, 0x67, 0x8C, 0xB1, 0xD6);
__EEPROM_DATA(0xFB, 0x20, 0x45, 0x6A, 0x8F, 0xB4, 0xD9, 0xFE);
__EEPROM_DATA(0x23, 0x48, 0x6D, 0x92, 0xB7, 0xDC, 0x01, 0x26);
__EEPROM_DATA(0x4B, 0x70, 0x95, 0xBA, 0xDF, 0x04, 0x29, 0x4E);
__EEPROM_DATA(0x73, 0x98, 0xBD, 0xE2, 0x07, 0x2C, 0x51, 0x76);
__EEPROM_DATA(0x9B, 0xC0, 0xE5, 0x0A, 0x2F, 0x54, 0x79, 0x9E);
__EEPROM_DATA(0xC3, 0xE8, 0x0D, 0x32, 0x57, 0x7C, 0xA1, 0xC6);
__EEPROM_DATA(0xEB, 0x10, 0x35, 0x5A, 0x7F, 0xA4, 0xC9, 0xEE);
__EEPROM_DATA(0x13, 0x38, 0x5D, 0x82, 0xA7, 0xCC, 0xF1, 0x16);
__EEPROM_DATA(0x3B, 0x60, 0x85, 0xAA, 0xCF, 0xF4, 0x19, 0x3E);
__EEPROM_DATA(0x63, 0x88, 0xAD, 0xFF, 0xFF, 0xFF, 0x00, 0xFF);

#define PATTERN_END 0x7B
#define EE_STATUS   0x7B
#define EE_OSCCAL   0x7C
#define EE_RESULT   0x7D
#define EE_COUNT    0x7E
#define EE_BADADDR  0x7F

static uint8_t ee_read(uint8_t addr) {
    EEADR = addr;
    EECON1bits.RD = 1;
    return EEDATA;
}

static void ee_write(uint8_t addr, uint8_t value) {
    if (ee_read(addr) == value) {
        return;
    }
    EEADR = addr;
    EEDATA = value;
    EECON1bits.WREN = 1;
    INTCONbits.GIE = 0;
    EECON2 = 0x55;
    EECON2 = 0xAA;
    EECON1bits.WR = 1;
    while (EECON1bits.WR) {
    }
    EECON1bits.WREN = 0;
    PIR1bits.EEIF = 0;
}

static void blink(uint8_t mask, uint8_t times, uint16_t on_ms) {
    for (uint8_t i = 0; i < times; i++) {
        GPIO |= mask;
        for (uint16_t t = 0; t < on_ms; t += 10) __delay_ms(10);
        GPIO &= (uint8_t)~mask;
        for (uint16_t t = 0; t < on_ms; t += 10) __delay_ms(10);
    }
}

static void fail(uint8_t code) {
    ee_write(EE_RESULT, (uint8_t)(0xE0 | code));
    GPIO = 0;
    while (1) {
        blink(0x02, code, 120);
        __delay_ms(1200);
    }
}

void main(void) {
    uint8_t status = STATUS;  // /TO sigue en 0 tras un reinicio por WDT
    ANSEL = 0;
    CMCON = 0x07;
    TRISIO = 0x3C;  // GP0 y GP1 salidas
    GPIO = 0;

    ee_write(EE_STATUS, status);
    ee_write(EE_OSCCAL, OSCCAL);  // el arranque de xc8 la cargó desde 0x3FF

    if (!(status & 0x10)) {
        fail(4);
    }

    uint8_t bad = 0xFF;
    for (uint8_t i = 0; i < PATTERN_END; i++) {
        if (ee_read(i) != (uint8_t)(i * 37u + 11u)) {
            bad = i;
            break;
        }
    }
    ee_write(EE_BADADDR, bad);
    if (bad != 0xFF) {
        fail(2);
    }

    uint8_t count = (uint8_t)(ee_read(EE_COUNT) + 1u);
    ee_write(EE_COUNT, count);
    if (ee_read(EE_COUNT) != count) {
        fail(3);
    }
    ee_write(EE_RESULT, 0xA0);

    GPIO = 0x02;
    __delay_ms(500);
    blink(0x01, count > 9 ? 9 : count, 300);
    __delay_ms(1500);
    while (1) {
        GPIO ^= 0x01;
        __delay_ms(500);
    }
}
