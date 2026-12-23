// Run after `npm run build` (tests the compiled output in dist/).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..', '..', '..');

test('SDK module loads without throwing', () => {
  // A malformed program ID throws inside `new PublicKey(...)` at import time.
  assert.doesNotThrow(() => require('../dist'));
});

test('PROGRAM_IDS match declare_id! in the Anchor programs', () => {
  const { PROGRAM_IDS } = require('../dist');
  const programs = {
    contentRegistry: 'content-registry',
    analysisMarketplace: 'analysis-marketplace',
    modelRegistry: 'model-registry',
    workerRegistry: 'worker-registry',
    rewards: 'rewards',
  };
  for (const [key, dir] of Object.entries(programs)) {
    const src = fs.readFileSync(path.join(repoRoot, 'programs', dir, 'src', 'lib.rs'), 'utf8');
    const match = src.match(/declare_id!\("([1-9A-HJ-NP-Za-km-z]+)"\)/);
    assert.ok(match, `declare_id! not found in ${dir}`);
    assert.strictEqual(PROGRAM_IDS[key].toBase58(), match[1], key);
  }
});

test('SDK, Anchor and SPL Token share the same PublicKey class', () => {
  const { PublicKey } = require('@solana/web3.js');
  const { web3 } = require('@coral-xyz/anchor');
  const { TOKEN_PROGRAM_ID } = require('@solana/spl-token');
  const { PROGRAM_IDS } = require('../dist');

  assert.strictEqual(web3.PublicKey, PublicKey);
  assert.ok(TOKEN_PROGRAM_ID instanceof PublicKey);
  assert.ok(PROGRAM_IDS.rewards instanceof PublicKey);
});
