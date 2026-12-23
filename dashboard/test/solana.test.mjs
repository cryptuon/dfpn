import assert from 'node:assert/strict'
import test from 'node:test'
import { PublicKey } from '@solana/web3.js'
import { fetchRewardAccount } from '../src/api/solana.ts'

test('reward lookup preserves the PDA and decodes web3.js Uint8Array data', async () => {
  const wallet = new PublicKey(new Uint8Array(32))
  const data = new Uint8Array(65)
  const view = new DataView(data.buffer)
  view.setBigUint64(40, 123n, true)
  view.setBigUint64(48, 456n, true)
  data[56] = 1
  view.setBigInt64(57, -1n, true)

  const connection = {
    async getAccountInfo(pda) {
      // Derived with web3.js 1.x for the all-zero wallet.
      assert.equal(pda.toBase58(), '7romH6cbPih4SjwdXyy6s85c6nsSLdjCsWRcL6xhXuU9')
      return { data }
    },
  }
  assert.deepEqual(await fetchRewardAccount(connection, wallet), {
    claimant: wallet.toBase58(),
    pendingAmount: 123,
    totalClaimed: 456,
    lastClaimAt: -1,
  })
})
