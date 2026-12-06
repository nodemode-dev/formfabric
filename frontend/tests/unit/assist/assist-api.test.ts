import { describe, it, expect } from 'vitest';
import { AssistError, cleanArgs, draftCalls } from '../../../src/workspace/assist/api';

describe('assistant form arguments', () => {
  it('leaves out empty fields and turns measurement fields into numbers', () => {
    const args = cleanArgs({ category: 'women_tops', chest: '92', waist: ' ', hip: '', unit: 'cm' }, ['chest', 'waist', 'hip']);
    expect(args).toEqual({ category: 'women_tops', chest: 92, unit: 'cm' });
  });

  it('reads a decimal comma the way it is typed in much of the world', () => {
    expect(cleanArgs({ chest: '92,5' }, ['chest'])).toEqual({ chest: 92.5 });
  });

  it('refuses a measurement that is not a number and names the field', () => {
    expect(() => cleanArgs({ hip: 'wide' }, ['hip'])).toThrowError(AssistError);
    expect(() => cleanArgs({ hip: 'wide' }, ['hip'])).toThrowError(/hip/);
  });

  it('keeps text fields as written, trimmed', () => {
    expect(cleanArgs({ garment: '  make a kurta  ' }, [])).toEqual({ garment: 'make a kurta' });
  });
});

describe('drafting a plan into the garment', () => {
  const rects = [
    { name: 'Front', x: 0, y: -470, width: 624, height: 470 },
    { name: 'Sleeve (cut 2)', x: 654, y: -348, width: 421, height: 348 },
  ];

  it('makes one rectangle command per piece with its size unchanged', () => {
    const calls = draftCalls(rects);
    expect(calls.map((c) => c.name)).toEqual(['pattern.rectangle', 'pattern.rectangle']);
    expect(calls.map((c) => [c.args.width, c.args.height, c.args.name])).toEqual([[624, 470, 'Front'], [421, 348, 'Sleeve (cut 2)']]);
  });

  it('moves every rectangle by the same offset so the layout keeps its gaps', () => {
    const calls = draftCalls(rects, [100, -50]);
    expect(calls.map((c) => [c.args.x, c.args.y])).toEqual([[100, -520], [754, -398]]);
    expect((calls[1].args.x as number) - (calls[0].args.x as number)).toBe(rects[1].x - rects[0].x);
  });
});
