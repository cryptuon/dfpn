import { Connection, PublicKey } from '@solana/web3.js'

const REWARDS_PROGRAM_ID = new PublicKey('4uQeVj5tqViQh7yWWGStvkEG1Zmhx6uasJtWCJziofM')
const REWARD_SEED = new TextEncoder().encode('reward')

export interface RewardAccount {
  claimant: string
  pendingAmount: number
  totalClaimed: number
  lastClaimAt: number | null
}

async function deriveRewardPDA(claimant: PublicKey): Promise<PublicKey> {
  const [pda] = await PublicKey.findProgramAddress(
    [REWARD_SEED, claimant.toBytes()],
    REWARDS_PROGRAM_ID,
  )
  return pda
}

export async function fetchRewardAccount(
  connection: Connection,
  walletPubkey: PublicKey,
): Promise<RewardAccount | null> {
  const pda = await deriveRewardPDA(walletPubkey)
  const accountInfo = await connection.getAccountInfo(pda)
  if (!accountInfo || !accountInfo.data) return null

  const data = accountInfo.data
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength)
  // Anchor discriminator: 8 bytes
  // claimant: 32 bytes
  // pending_amount: 8 bytes (u64 LE)
  // total_claimed: 8 bytes (u64 LE)
  // last_claim_at: 1 byte option + 8 bytes i64 LE
  const offset = 8
  const claimant = new PublicKey(data.subarray(offset, offset + 32)).toBase58()
  const pendingAmount = Number(view.getBigUint64(offset + 32, true))
  const totalClaimed = Number(view.getBigUint64(offset + 40, true))
  const hasLastClaim = data[offset + 48] === 1
  const lastClaimAt = hasLastClaim ? Number(view.getBigInt64(offset + 49, true)) : null

  return { claimant, pendingAmount, totalClaimed, lastClaimAt }
}
