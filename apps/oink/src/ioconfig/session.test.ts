import { beforeEach, describe, expect, it } from 'vitest';
import { CARD_W, GAP } from './geometry';
import { cardPosition, ensurePositions, resetIoSession, setCardPosition } from './session';

beforeEach(resetIoSession);

describe('io session positions', () => {
  it('lays new cards out in a row and keeps remembered positions', () => {
    ensurePositions(['a', 'b']);
    expect(cardPosition('a')).toEqual({ x: 0, y: 0 });
    expect(cardPosition('b')).toEqual({ x: CARD_W + GAP, y: 0 });
    setCardPosition('a', 500, 240);
    ensurePositions(['a', 'b', 'c']);
    expect(cardPosition('a')).toEqual({ x: 500, y: 240 });
    expect(cardPosition('c')).toEqual({ x: 500 + CARD_W + GAP, y: 0 });
  });

  it('defaults unknown cards to the origin and resets for tests', () => {
    expect(cardPosition('nobody')).toEqual({ x: 0, y: 0 });
    ensurePositions(['a']);
    resetIoSession();
    expect(cardPosition('a')).toEqual({ x: 0, y: 0 });
  });
});
