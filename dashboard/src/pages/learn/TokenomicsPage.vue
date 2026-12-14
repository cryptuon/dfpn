<script setup lang="ts">
import ComparisonTable from '../../components/learn/ComparisonTable.vue'

const slashingColumns = [
  { key: 'violation', label: 'Violation' },
  { key: 'penalty', label: 'Penalty (design idea)' },
]

const slashingRows = [
  { violation: 'Invalid Results', penalty: '10% of stake' },
  { violation: 'Missed Deadlines', penalty: '1-3% of stake' },
  { violation: 'Repeated Failures', penalty: 'Progressive escalation' },
  { violation: 'Fraud or Collusion', penalty: '25-50% of stake' },
]
</script>

<template>
  <div class="space-y-8">
    <!-- Title -->
    <div>
      <h2 class="text-2xl font-bold text-white">DFPN Token Design (Withdrawn)</h2>
      <p class="text-gray-400 mt-2">Updated December 2026.</p>
    </div>

    <!-- Notice -->
    <div class="bg-dfpn-surface border border-dfpn-border rounded-xl p-6 space-y-4 text-gray-300 leading-relaxed">
      <p>
        The earlier token design for DFPN has been withdrawn. It included allocations and sales that the
        Cryptuon Research community rules out.
      </p>
      <p>
        Whether DFPN ever has a token is for the community to decide by consensus, once it is ready for mainnet.
        Any token would be earned through contribution or protocol work and never sold, with no team, advisor or
        investor allocation, and the maintainer bound by the same rules as every contributor.
      </p>
      <p>
        Cryptuon Research is community-driven, with no company or legal entity behind it; a DAO will be formed as
        the community grows.
      </p>
    </div>

    <!-- Operator stake -->
    <div>
      <h3 class="text-lg font-semibold text-white mb-4">Operator Stake (Design Idea)</h3>
      <p class="text-gray-400 mb-4">
        Workers and model developers lock a slashable stake as a bond when they register, so that dishonest
        detection is expensive. Stake amounts are not set, and a stake pays no returns by itself: operators earn
        only a share of fees for work done.
      </p>
      <ComparisonTable :columns="slashingColumns" :rows="slashingRows" />
    </div>
  </div>
</template>
