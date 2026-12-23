const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const test = require('node:test');
const { PublicKey, SystemProgram, SYSVAR_RENT_PUBKEY } = require('@solana/web3.js');
const { TOKEN_PROGRAM_ID } = require('@solana/spl-token');
const sdk = require('../dist');
const { DISCRIMINATORS } = require('../dist/instructions');

const hash = name => createHash('sha256').update(name).digest().subarray(0, 8);
const discriminator = name => hash('global:' + name);

test('all instruction discriminators use the Anchor global namespace', () => {
  for (const [builder, bytes] of Object.entries(DISCRIMINATORS)) {
    const name = builder.replace(/[A-Z]/g, letter => '_' + letter.toLowerCase());
    assert.deepEqual(bytes, discriminator(name), name);
  }
});

const [owner, request, source, escrow, dfpnMint, workerAccount, commit, reveal,
  model, feeVault, treasury, epochConfig, content, rewardAccount, secondReveal] =
  Array.from({ length: 15 }, (_, i) => new PublicKey(i + 1));
const market = sdk.PROGRAM_IDS.analysisMarketplace;
const contentHash = Buffer.alloc(32, 7);
const storageUri = 'aé';
const uriBytes = Buffer.from('0300000061c3a9', 'hex');
const modalities = [sdk.Modality.ImageAuthenticity, sdk.Modality.AudioAuthenticity];
const amount = 0x8070605040302010n;
const amountBytes = Buffer.from('1020304050607080', 'hex');
const params = { contentHash, storageUri, modalities, minWorkers: 3, feeAmount: amount, deadline: -2 };

const meta = (pubkey, isWritable = false, isSigner = false) => ({ pubkey, isWritable, isSigner });
const writable = key => meta(key, true);
const payer = meta(owner, true, true);
const signer = meta(owner, false, true);
const system = meta(SystemProgram.programId);
const token = meta(TOKEN_PROGRAM_ID);

function check(ix, programId, name, args, keys) {
  assert.deepEqual(ix.programId, programId);
  assert.deepEqual(ix.data, Buffer.concat([discriminator(name), ...args]));
  assert.deepEqual(ix.keys, keys);
}

test('CreateRequest', () => {
  const ix = sdk.createRequestInstruction({
    ...params, requester: owner, request, feeSource: source, feeVault: escrow, dfpnMint,
    nonce: 0x0102030405060708n,
  });
  check(ix, market, 'create_request', [
    contentHash, uriBytes, Buffer.from([5, 3]), amountBytes,
    Buffer.from('feffffffffffffff0807060504030201', 'hex'),
  ], [payer, writable(request), writable(source), writable(escrow), meta(dfpnMint),
    token, system, meta(SYSVAR_RENT_PUBKEY)]);
});

test('CommitResultCtx', () => {
  const commitment = Buffer.alloc(32, 8);
  const ix = sdk.commitResultInstruction({ worker: owner, request, workerAccount, commit, commitment });
  check(ix, market, 'commit_result', [commitment],
    [payer, writable(request), meta(workerAccount), writable(commit), system]);
});

test('RevealResultCtx', () => {
  const detectionsHash = Buffer.alloc(32, 9);
  const salt = Buffer.alloc(16, 10);
  const ix = sdk.revealResultInstruction({
    worker: owner, request, commit, reveal, model, verdict: 1, confidence: 91, detectionsHash, salt,
  });
  check(ix, market, 'reveal_result', [Buffer.from([1, 91]), detectionsHash, salt],
    [payer, writable(request), writable(commit), writable(reveal), meta(model), system]);
});

test('FinalizeRequest with remaining reveal accounts', () => {
  const ix = sdk.finalizeRequestInstruction({
    authority: owner, request, feeEscrow: escrow, feeVault, treasury, epochConfig,
    reveals: [reveal, secondReveal],
  });
  check(ix, market, 'finalize_request', [], [
    payer, writable(request), writable(escrow), writable(feeVault), writable(treasury),
    writable(epochConfig), meta(sdk.PROGRAM_IDS.rewards), token, meta(reveal), meta(secondReveal),
  ]);
});

test('CancelRequest', () => {
  const ix = sdk.cancelRequestInstruction({
    requester: owner, request, feeVault: escrow, feeDestination: source,
  });
  check(ix, market, 'cancel_request', [],
    [signer, writable(request), writable(escrow), writable(source), token]);
});

test('RegisterContent', () => {
  const ix = sdk.registerContentInstruction({
    creator: owner, content, contentHash, mediaType: sdk.MediaType.Video, storageUri,
  });
  check(ix, sdk.PROGRAM_IDS.contentRegistry, 'register_content',
    [contentHash, Buffer.from([1]), uriBytes], [payer, writable(content), system]);
});

test('RegisterWorker', () => {
  const ix = sdk.registerWorkerInstruction({
    operator: owner, worker: workerAccount, stakeSource: source, stakeVault: feeVault,
    modalities, stakeAmount: amount,
  });
  check(ix, sdk.PROGRAM_IDS.workerRegistry, 'register_worker', [Buffer.from([5]), amountBytes],
    [payer, writable(workerAccount), writable(source), writable(feeVault), token, system]);
});

test('ClaimRewards', () => {
  const ix = sdk.claimRewardsInstruction({ claimant: owner, rewardAccount, tokenDestination: source,
    treasury, feeVault });
  check(ix, sdk.PROGRAM_IDS.rewards, 'claim_rewards', [],
    [signer, writable(treasury), writable(rewardAccount), writable(source), writable(feeVault), token]);
});

test('create and cancel derive the same escrow from the stored hash and nonce', async () => {
  const sent = [];
  const [treasuryPDA] = PublicKey.findProgramAddressSync(
    [Buffer.from('treasury')], sdk.PROGRAM_IDS.rewards
  );
  const connection = {
    async getAccountInfo(id) {
      if (id.equals(treasuryPDA)) {
        return {
          owner: sdk.PROGRAM_IDS.rewards,
          data: Buffer.concat([hash('account:Treasury'), owner.toBuffer(), dfpnMint.toBuffer()]),
        };
      }
      assert.deepEqual(id, requestId);
      return { data: Buffer.concat([
        hash('account:AnalysisRequest'), PublicKey.default.toBuffer(), contentHash, uriBytes,
        Buffer.from([5, 3]), amountBytes, Buffer.alloc(24), // three timestamps
        Buffer.alloc(3), nonce, Buffer.alloc(32), // status, counts and trailing fields
      ]) };
    },
  };
  const client = new sdk.DFPNClient(connection, { publicKey: PublicKey.default });
  client.sendTransaction = async tx => sent.push(tx.instructions[0]);
  const { requestId } = await client.createRequest(params);
  const nonce = sent[0].data.subarray(-8);
  const expected = PublicKey.findProgramAddressSync(
    [Buffer.from('fee_vault'), Buffer.from('request'), contentHash, nonce], market
  );
  assert.deepEqual(sent[0].keys[3], writable(expected[0]));
  assert.deepEqual(sdk.deriveFeeEscrowPDA(contentHash, nonce.readBigUInt64LE()), expected);
  assert.ok(sent[0].keys[4].pubkey.equals(dfpnMint));
  await client.cancelRequest(requestId);
  assert.deepEqual(sent[1].keys[2], writable(expected[0]));
});
