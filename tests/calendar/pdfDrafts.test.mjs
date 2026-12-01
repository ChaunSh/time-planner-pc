import test from 'node:test';
import assert from 'node:assert/strict';
import { readPdfDrafts } from '../../src/pages/pdfDrafts.ts';

test('structured bilingual PDF drafts can be restored and reviewed individually', () => {
  const one = { kind: 'holiday', startDate: '2026-10-01', endDate: '2026-10-02', page: 2,
    sourceName: 'calendar.pdf', title: { zh: '假期', en: 'Holiday' }, description: { zh: '休息', en: 'Break' } };
  const two = { ...one, page: 3, kind: 'exam' };
  const restored = readPdfDrafts(JSON.stringify([one, two]));
  assert.deepEqual(restored, [one, two]);
  assert.deepEqual(readPdfDrafts(JSON.stringify(restored.filter((_, i) => i !== 0))), [two]);
  assert.deepEqual(readPdfDrafts('not json'), []);
  assert.deepEqual(readPdfDrafts(JSON.stringify([{ ...one, page: 0 }, { ...one, title: { zh: '假期' } }])), []);
});
