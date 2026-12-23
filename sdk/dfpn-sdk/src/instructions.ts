/**
 * Instruction builders for DFPN programs
 *
 * These functions build Solana instructions for interacting with DFPN programs.
 * They use manual instruction encoding to avoid IDL dependencies.
 */

import { createHash } from 'crypto';
import {
  PublicKey,
  SYSVAR_RENT_PUBKEY,
  TransactionInstruction,
  SystemProgram,
} from '@solana/web3.js';
import { TOKEN_PROGRAM_ID } from '@solana/spl-token';

import { PROGRAM_IDS } from './constants';
import { Modality, MediaType } from './types';
import { modalitiesToBits } from './utils';

// Discriminators (first 8 bytes of SHA256 hash of "global:<instruction_name>")
function discriminator(name: string): Buffer {
  return createHash('sha256').update(`global:${name}`).digest().subarray(0, 8);
}

export const DISCRIMINATORS = {
  // Analysis Marketplace
  createRequest: discriminator('create_request'),
  commitResult: discriminator('commit_result'),
  revealResult: discriminator('reveal_result'),
  finalizeRequest: discriminator('finalize_request'),
  cancelRequest: discriminator('cancel_request'),

  // Content Registry
  registerContent: discriminator('register_content'),

  // Worker Registry
  registerWorker: discriminator('register_worker'),
  updateWorker: discriminator('update_worker'),
  requestUnstake: discriminator('request_unstake'),
  withdrawStake: discriminator('withdraw_stake'),

  // Model Registry
  registerModel: discriminator('register_model'),
  updateModel: discriminator('update_model'),

  // Rewards
  claimRewards: discriminator('claim_rewards'),
};

/**
 * Create analysis request instruction
 */
export function createRequestInstruction(params: {
  requester: PublicKey;
  request: PublicKey;
  feeSource: PublicKey;
  feeVault: PublicKey;
  dfpnMint: PublicKey;
  contentHash: Uint8Array;
  storageUri: string;
  modalities: Modality[];
  minWorkers: number;
  feeAmount: bigint;
  deadline: number;
  nonce: bigint;
}): TransactionInstruction {
  const {
    requester,
    request,
    feeSource,
    feeVault,
    dfpnMint,
    contentHash,
    storageUri,
    modalities,
    minWorkers,
    feeAmount,
    deadline,
    nonce,
  } = params;

  // Encode instruction data
  const modalityBits = modalitiesToBits(modalities);

  const data = Buffer.concat([
    DISCRIMINATORS.createRequest,
    Buffer.from(contentHash),
    encodeString(storageUri),
    Buffer.from([modalityBits]),
    Buffer.from([minWorkers]),
    encodeU64(feeAmount),
    encodeI64(BigInt(deadline)),
    encodeU64(nonce),
  ]);

  return new TransactionInstruction({
    keys: [
      { pubkey: requester, isSigner: true, isWritable: true },
      { pubkey: request, isSigner: false, isWritable: true },
      { pubkey: feeSource, isSigner: false, isWritable: true },
      { pubkey: feeVault, isSigner: false, isWritable: true },
      { pubkey: dfpnMint, isSigner: false, isWritable: false },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
      { pubkey: SYSVAR_RENT_PUBKEY, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.analysisMarketplace,
    data,
  });
}

/**
 * Commit result instruction
 */
export function commitResultInstruction(params: {
  worker: PublicKey;
  workerAccount: PublicKey;
  request: PublicKey;
  commit: PublicKey;
  commitment: Uint8Array;
}): TransactionInstruction {
  const { worker, workerAccount, request, commit, commitment } = params;

  const data = Buffer.concat([
    DISCRIMINATORS.commitResult,
    Buffer.from(commitment),
  ]);

  return new TransactionInstruction({
    keys: [
      { pubkey: worker, isSigner: true, isWritable: true },
      { pubkey: request, isSigner: false, isWritable: true },
      { pubkey: workerAccount, isSigner: false, isWritable: false },
      { pubkey: commit, isSigner: false, isWritable: true },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.analysisMarketplace,
    data,
  });
}

/**
 * Reveal result instruction
 */
export function revealResultInstruction(params: {
  worker: PublicKey;
  request: PublicKey;
  commit: PublicKey;
  reveal: PublicKey;
  model: PublicKey;
  verdict: number;
  confidence: number;
  detectionsHash: Uint8Array;
  salt: Uint8Array;
}): TransactionInstruction {
  const {
    worker,
    request,
    commit,
    reveal,
    model,
    verdict,
    confidence,
    detectionsHash,
    salt,
  } = params;

  const data = Buffer.concat([
    DISCRIMINATORS.revealResult,
    Buffer.from([verdict]),
    Buffer.from([confidence]),
    Buffer.from(detectionsHash),
    Buffer.from(salt),
  ]);

  return new TransactionInstruction({
    keys: [
      { pubkey: worker, isSigner: true, isWritable: true },
      { pubkey: request, isSigner: false, isWritable: true },
      { pubkey: commit, isSigner: false, isWritable: true },
      { pubkey: reveal, isSigner: false, isWritable: true },
      { pubkey: model, isSigner: false, isWritable: false },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.analysisMarketplace,
    data,
  });
}

/**
 * Finalize request instruction
 */
export function finalizeRequestInstruction(params: {
  authority: PublicKey;
  request: PublicKey;
  feeVault: PublicKey;
  treasury: PublicKey;
  feeEscrow: PublicKey;
  epochConfig: PublicKey;
  reveals: PublicKey[];
}): TransactionInstruction {
  const { authority, request, feeEscrow, feeVault, treasury, epochConfig, reveals } = params;

  const data = DISCRIMINATORS.finalizeRequest;

  const keys = [
    { pubkey: authority, isSigner: true, isWritable: true },
    { pubkey: request, isSigner: false, isWritable: true },
    { pubkey: feeEscrow, isSigner: false, isWritable: true },
    { pubkey: feeVault, isSigner: false, isWritable: true },
    { pubkey: treasury, isSigner: false, isWritable: true },
    { pubkey: epochConfig, isSigner: false, isWritable: true },
    { pubkey: PROGRAM_IDS.rewards, isSigner: false, isWritable: false },
    { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
    // Add reveal accounts as remaining accounts
    ...reveals.map((reveal) => ({
      pubkey: reveal,
      isSigner: false,
      isWritable: false,
    })),
  ];

  return new TransactionInstruction({
    keys,
    programId: PROGRAM_IDS.analysisMarketplace,
    data,
  });
}

/**
 * Cancel request instruction
 */
export function cancelRequestInstruction(params: {
  requester: PublicKey;
  request: PublicKey;
  feeVault: PublicKey;
  feeDestination: PublicKey;
}): TransactionInstruction {
  const { requester, request, feeVault, feeDestination } = params;

  const data = DISCRIMINATORS.cancelRequest;

  return new TransactionInstruction({
    keys: [
      { pubkey: requester, isSigner: true, isWritable: false },
      { pubkey: request, isSigner: false, isWritable: true },
      { pubkey: feeVault, isSigner: false, isWritable: true },
      { pubkey: feeDestination, isSigner: false, isWritable: true },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.analysisMarketplace,
    data,
  });
}

/**
 * Register content instruction
 */
export function registerContentInstruction(params: {
  creator: PublicKey;
  content: PublicKey;
  contentHash: Uint8Array;
  mediaType: MediaType;
  storageUri: string;
}): TransactionInstruction {
  const { creator, content, contentHash, mediaType, storageUri } = params;

  const mediaTypeValue = mediaType === MediaType.Image ? 0 : mediaType === MediaType.Video ? 1 : 2;

  const data = Buffer.concat([
    DISCRIMINATORS.registerContent,
    Buffer.from(contentHash),
    Buffer.from([mediaTypeValue]),
    encodeString(storageUri),
  ]);

  return new TransactionInstruction({
    keys: [
      { pubkey: creator, isSigner: true, isWritable: true },
      { pubkey: content, isSigner: false, isWritable: true },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.contentRegistry,
    data,
  });
}

/**
 * Register worker instruction
 */
export function registerWorkerInstruction(params: {
  operator: PublicKey;
  worker: PublicKey;
  stakeSource: PublicKey;
  stakeVault: PublicKey;
  modalities: Modality[];
  stakeAmount: bigint;
}): TransactionInstruction {
  const { operator, worker, stakeSource, stakeVault, modalities, stakeAmount } = params;

  const modalityBits = modalitiesToBits(modalities);

  const data = Buffer.concat([
    DISCRIMINATORS.registerWorker,
    Buffer.from([modalityBits]),
    encodeU64(stakeAmount),
  ]);

  return new TransactionInstruction({
    keys: [
      { pubkey: operator, isSigner: true, isWritable: true },
      { pubkey: worker, isSigner: false, isWritable: true },
      { pubkey: stakeSource, isSigner: false, isWritable: true },
      { pubkey: stakeVault, isSigner: false, isWritable: true },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.workerRegistry,
    data,
  });
}

/**
 * Claim rewards instruction
 */
export function claimRewardsInstruction(params: {
  claimant: PublicKey;
  rewardAccount: PublicKey;
  tokenDestination: PublicKey;
  treasury: PublicKey;
  feeVault: PublicKey;
}): TransactionInstruction {
  const { claimant, rewardAccount, tokenDestination, treasury, feeVault } = params;

  const data = DISCRIMINATORS.claimRewards;

  return new TransactionInstruction({
    keys: [
      { pubkey: claimant, isSigner: true, isWritable: false },
      { pubkey: treasury, isSigner: false, isWritable: true },
      { pubkey: rewardAccount, isSigner: false, isWritable: true },
      { pubkey: tokenDestination, isSigner: false, isWritable: true },
      { pubkey: feeVault, isSigner: false, isWritable: true },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
    ],
    programId: PROGRAM_IDS.rewards,
    data,
  });
}

// ============================================================================
// Encoding utilities
// ============================================================================

function encodeU64(value: bigint): Buffer {
  const buffer = Buffer.alloc(8);
  buffer.writeBigUInt64LE(value);
  return buffer;
}

function encodeI64(value: bigint): Buffer {
  const buffer = Buffer.alloc(8);
  buffer.writeBigInt64LE(value);
  return buffer;
}

function encodeString(str: string): Buffer {
  const strBuffer = Buffer.from(str);
  const lenBuffer = Buffer.alloc(4);
  lenBuffer.writeUInt32LE(strBuffer.length);
  return Buffer.concat([lenBuffer, strBuffer]);
}
