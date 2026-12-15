import test from 'node:test';
import assert from 'node:assert/strict';

import { splitScript } from '../dist/index.js';

test('a script splits on sentence marks and keeps closing quotes', () => {
    const chunks = splitScript('先看水位。他说：“到了！”然后回落？');
    assert.deepEqual(chunks.map((chunk) => chunk.text), ['先看水位。', '他说：“到了！”', '然后回落？']);
    assert.deepEqual(chunks.map((chunk) => chunk.chars), [5, 8, 5]);
});

test('an over-long sentence splits at soft breaks without rewriting text', () => {
    const sentence = '先看水位到达阈值然后回落，再看第二轮蓄水到达同样的阈值，最后回到起点。';
    const chunks = splitScript(sentence, { maxChars: 16 });
    assert.ok(chunks.length > 1, `expected several chunks, got ${JSON.stringify(chunks)}`);
    assert.ok(chunks.every((chunk) => chunk.chars <= 16), JSON.stringify(chunks));
    assert.equal(chunks.map((chunk) => chunk.text).join(''), sentence, '切分不改写文本');
});

test('an empty script or a zero budget is refused', () => {
    assert.throws(() => splitScript('  \n\t '), /no text to speak/);
    assert.throws(() => splitScript('先看', { maxChars: 0 }), /positive max_chars/);
});
