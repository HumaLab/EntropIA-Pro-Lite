/** @vitest-environment jsdom */

import { describe, expect, it } from 'vitest'
import { landingSlot, slotFromPointerY } from './pointer-reorder'

describe('slotFromPointerY', () => {
  it('devuelve el primer hueco cuyo punto medio queda bajo el puntero', () => {
    // Dos tarjetas de 40px: puntos medios en 20 y 60.
    expect(slotFromPointerY([20, 60], 5)).toBe(0)
    expect(slotFromPointerY([20, 60], 20)).toBe(1)
    expect(slotFromPointerY([20, 60], 59)).toBe(1)
    expect(slotFromPointerY([20, 60], 60)).toBe(2)
    expect(slotFromPointerY([20, 60], 200)).toBe(2)
  })

  it('sin tarjetas el único hueco es el final', () => {
    expect(slotFromPointerY([], 100)).toBe(0)
  })

  it('sujeta el hueco al rango válido', () => {
    expect(slotFromPointerY([20, 60], -50)).toBe(0)
  })
})

describe('landingSlot', () => {
  it('un hueco igual a la posición actual es un no-op', () => {
    // Tres campos, el arrastrado está en 0 y el puntero sigue en su hueco.
    expect(landingSlot({ from: 0, rawSlot: 0, count: 3 })).toBeNull()
    expect(landingSlot({ from: 0, rawSlot: 1, count: 3 })).toBeNull()
  })

  it('un hueco posterior descuenta la tarjeta arrastrada', () => {
    // Arrastrar la primera al final: hueco bruto 3, aterriza en 2.
    expect(landingSlot({ from: 0, rawSlot: 3, count: 3 })).toBe(2)
    expect(landingSlot({ from: 0, rawSlot: 2, count: 3 })).toBe(1)
  })

  it('un hueco anterior no se ajusta', () => {
    expect(landingSlot({ from: 2, rawSlot: 0, count: 3 })).toBe(0)
    expect(landingSlot({ from: 2, rawSlot: 1, count: 3 })).toBe(1)
  })

  it('sujeta un hueco fuera de rango antes de decidir el no-op', () => {
    expect(landingSlot({ from: 1, rawSlot: 99, count: 3 })).toBe(2)
    expect(landingSlot({ from: 1, rawSlot: -4, count: 3 })).toBe(0)
  })
})
