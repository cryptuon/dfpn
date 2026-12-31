//! Solana RPC client for DFPN operations

use anyhow::{anyhow, Result};
use borsh::BorshDeserialize;
use dfpn_shared::{cpi, seeds};
use solana_commitment_config::CommitmentConfig;
use solana_rpc_client::rpc_client::RpcClient;
use solana_sdk::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::Transaction,
};
use solana_sdk_ids::system_program;
use std::str::FromStr;

use crate::config::Config;

// SPL Token and Associated Token Account program IDs. Defined here rather than
// pulling in spl-token, whose Solana 1.x types do not mix with solana-sdk 2.x.
const TOKEN_PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const ASSOCIATED_TOKEN_PROGRAM_ID: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";

fn spl_token_program_id() -> Pubkey {
    Pubkey::from_str(TOKEN_PROGRAM_ID).expect("valid token program id")
}

// Program IDs (from Anchor.toml)
const WORKER_REGISTRY_ID: &str = "HmbTLCmaGvZhKnn1Zfa1JVnp7vkMV4DYVxPLWBVoN65L";
const ANALYSIS_MARKETPLACE_ID: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
const REWARDS_ID: &str = "4uQeVj5tqViQh7yWWGStvkEG1Zmhx6uasJtWCJziofM";

// PDA seeds
const SEED_WORKER: &[u8] = b"worker";
const SEED_COMMIT: &[u8] = b"commit";
const SEED_REVEAL: &[u8] = b"reveal";
const SEED_REWARD: &[u8] = b"reward";

/// Anchor instruction discriminator: `sha256("global:<name>")[..8]`.
///
/// Computed instead of hardcoded so it cannot drift from what the on-chain
/// programs expect.
pub(crate) fn anchor_sighash(name: &str) -> [u8; 8] {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(format!("global:{name}").as_bytes());
    let mut out = [0u8; 8];
    out.copy_from_slice(&hash[..8]);
    out
}

/// Worker status from on-chain account
#[derive(Debug)]
pub struct WorkerStatus {
    pub operator: String,
    pub stake: u64,
    pub reputation_score: u32,
    pub status: WorkerStatusEnum,
    pub tasks_completed: u64,
    pub tasks_failed: u64,
}

#[derive(Debug, Clone, Copy)]
pub enum WorkerStatusEnum {
    Active,
    Inactive,
    Slashed,
    Unbonding { unlock_slot: u64 },
}

/// Available task from the marketplace
#[derive(Debug, Clone, serde::Deserialize)]
pub struct AvailableTask {
    #[serde(rename = "id")]
    pub request_id: String,
    pub content_hash: String, // Hex-encoded hash from indexer
    pub storage_uri: String,
    pub modalities: u8,
    pub fee_amount: u64,
    pub deadline: i64,
    pub commit_deadline: i64,
}

impl AvailableTask {
    /// Parse content hash from hex string to bytes
    pub fn content_hash_bytes(&self) -> [u8; 32] {
        let mut arr = [0u8; 32];
        // Simple hex decode without external crate
        let clean = self.content_hash.trim_start_matches("0x");
        if clean.len() == 64 {
            for (i, chunk) in clean.as_bytes().chunks(2).enumerate() {
                if i >= 32 {
                    break;
                }
                let s = std::str::from_utf8(chunk).unwrap_or("00");
                arr[i] = u8::from_str_radix(s, 16).unwrap_or(0);
            }
        }
        arr
    }
}

/// Pending rewards
#[derive(Debug)]
pub struct PendingRewards {
    pub pending: u64,
    pub total_claimed: u64,
}

/// On-chain worker account data (for deserialization)
#[derive(BorshDeserialize, Debug)]
struct WorkerAccountData {
    pub discriminator: [u8; 8],
    pub operator: [u8; 32],
    pub stake: u64,
    pub reputation_score: u32,
    pub supported_modalities: u8,
    pub tasks_completed: u64,
    pub tasks_failed: u64,
    pub last_active_slot: u64,
    pub status: WorkerStatusData,
    pub pending_unstake: u64,
    pub unstake_unlock_slot: u64,
    pub bump: u8,
}

/// Mirrors `dfpn_shared::WorkerStatus`. Borsh encodes the `Unbonding` variant
/// with its `unlock_slot` inline, so the status is not a fixed single byte.
#[derive(BorshDeserialize, Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerStatusData {
    Active,
    Inactive,
    Slashed,
    Unbonding { unlock_slot: u64 },
}

/// Decode an Anchor account, ignoring trailing padding bytes that
/// `try_from_slice` would reject.
fn decode_account<T: BorshDeserialize>(data: &[u8]) -> std::io::Result<T> {
    let mut slice = data;
    T::deserialize(&mut slice)
}

/// On-chain reward account data
#[derive(BorshDeserialize, Debug)]
struct RewardAccountData {
    pub discriminator: [u8; 8],
    pub claimant: [u8; 32],
    pub pending_amount: u64,
    pub total_claimed: u64,
    pub last_claim_at: i64,
    pub bump: u8,
}

/// DFPN client for interacting with Solana programs
pub struct DfpnClient {
    rpc_client: RpcClient,
    wallet: Keypair,
    config: Config,
    worker_registry_id: Pubkey,
    marketplace_id: Pubkey,
    rewards_id: Pubkey,
}

impl DfpnClient {
    /// Create a new DFPN client
    pub fn new(config: &Config) -> Result<Self> {
        let rpc_client = RpcClient::new_with_commitment(
            config.rpc_url.clone(),
            CommitmentConfig::confirmed(),
        );

        // Load wallet
        let wallet_path = shellexpand::tilde(&config.wallet_path).to_string();
        let wallet_bytes = std::fs::read(&wallet_path)?;
        let wallet = Keypair::try_from(serde_json::from_slice::<Vec<u8>>(&wallet_bytes)?.as_slice())?;

        // Parse program IDs
        let worker_registry_id = Pubkey::from_str(WORKER_REGISTRY_ID)?;
        let marketplace_id = Pubkey::from_str(ANALYSIS_MARKETPLACE_ID)?;
        let rewards_id = Pubkey::from_str(REWARDS_ID)?;

        Ok(Self {
            rpc_client,
            wallet,
            config: config.clone(),
            worker_registry_id,
            marketplace_id,
            rewards_id,
        })
    }

    /// Get the worker's public key
    pub fn pubkey(&self) -> Pubkey {
        self.wallet.pubkey()
    }

    /// Derive worker PDA
    pub fn derive_worker_pda(&self, operator: &Pubkey) -> (Pubkey, u8) {
        Pubkey::find_program_address(
            &[SEED_WORKER, operator.as_ref()],
            &self.worker_registry_id,
        )
    }

    /// Derive commit PDA
    pub fn derive_commit_pda(&self, request: &Pubkey, worker: &Pubkey) -> (Pubkey, u8) {
        Pubkey::find_program_address(
            &[SEED_COMMIT, request.as_ref(), worker.as_ref()],
            &self.marketplace_id,
        )
    }

    /// Derive reveal PDA
    pub fn derive_reveal_pda(&self, request: &Pubkey, worker: &Pubkey) -> (Pubkey, u8) {
        Pubkey::find_program_address(
            &[SEED_REVEAL, request.as_ref(), worker.as_ref()],
            &self.marketplace_id,
        )
    }

    /// Derive reward PDA
    pub fn derive_reward_pda(&self, claimant: &Pubkey) -> (Pubkey, u8) {
        Pubkey::find_program_address(
            &[SEED_REWARD, claimant.as_ref()],
            &self.rewards_id,
        )
    }

    fn operator_token_account(&self) -> Result<Pubkey> {
        let mint = Pubkey::from_str(&self.config.dfpn_mint)
            .map_err(|e| anyhow!("Invalid dfpn_mint in worker config: {}", e))?;
        Ok(Pubkey::find_program_address(
            &[
                self.pubkey().as_ref(),
                spl_token_program_id().as_ref(),
                mint.as_ref(),
            ],
            &Pubkey::from_str(ASSOCIATED_TOKEN_PROGRAM_ID).expect("valid ATA program id"),
        )
        .0)
    }

    fn stake_accounts(&self, operator: AccountMeta) -> Result<Vec<AccountMeta>> {
        let (worker, _) = self.derive_worker_pda(&operator.pubkey);
        let (vault, _) = Pubkey::find_program_address(
            &[seeds::STAKE_VAULT, seeds::WORKER],
            &self.worker_registry_id,
        );
        Ok(vec![
            operator,
            AccountMeta::new(worker, false),
            AccountMeta::new(self.operator_token_account()?, false),
            AccountMeta::new(vault, false),
            AccountMeta::new_readonly(spl_token_program_id(), false),
        ])
    }

    fn register_worker_instruction(&self, stake: u64, modalities: u8) -> Result<Instruction> {
        // Anchor format: 8-byte discriminator + args in declaration order
        // (supported_modalities: u8, stake_amount: u64).
        let mut data = anchor_sighash("register_worker").to_vec();
        data.push(modalities);
        data.extend_from_slice(&stake.to_le_bytes());

        let mut accounts = self.stake_accounts(AccountMeta::new(self.pubkey(), true))?;
        accounts.push(AccountMeta::new_readonly(system_program::id(), false));

        Ok(Instruction {
            program_id: self.worker_registry_id,
            accounts,
            data,
        })
    }

    /// Register as a new worker
    pub async fn register_worker(&self, stake: u64, modalities: u8) -> Result<String> {
        tracing::info!(
            "Registering worker {} with stake {} and modalities {}",
            self.pubkey(),
            stake,
            modalities
        );

        let instruction = self.register_worker_instruction(stake, modalities)?;
        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        tracing::info!("Worker registered: {}", signature);

        Ok(signature.to_string())
    }

    fn worker_account(&self) -> Result<WorkerAccountData> {
        let (worker_pda, _) = self.derive_worker_pda(&self.pubkey());

        let account = self
            .rpc_client
            .get_account(&worker_pda)
            .map_err(|e| anyhow!("Failed to fetch worker account: {}", e))?;

        decode_account(&account.data)
            .map_err(|e| anyhow!("Failed to deserialize worker account: {}", e))
    }

    /// Get worker status from on-chain account
    pub async fn get_worker_status(&self) -> Result<WorkerStatus> {
        let worker_data = self.worker_account()?;
        let status = match worker_data.status {
            WorkerStatusData::Active => WorkerStatusEnum::Active,
            WorkerStatusData::Inactive => WorkerStatusEnum::Inactive,
            WorkerStatusData::Slashed => WorkerStatusEnum::Slashed,
            WorkerStatusData::Unbonding { unlock_slot } => {
                WorkerStatusEnum::Unbonding { unlock_slot }
            }
        };

        Ok(WorkerStatus {
            operator: Pubkey::new_from_array(worker_data.operator).to_string(),
            stake: worker_data.stake,
            reputation_score: worker_data.reputation_score,
            status,
            tasks_completed: worker_data.tasks_completed,
            tasks_failed: worker_data.tasks_failed,
        })
    }

    /// Get available tasks matching worker's modalities
    pub async fn get_available_tasks(&self, limit: usize) -> Result<Vec<AvailableTask>> {
        let modalities = crate::parse_modalities(&self.config.worker.modalities.join(","))?;
        let url = format!(
            "{}/requests?status=Open&modalities={modalities}&limit={limit}",
            self.config.indexer_url.trim_end_matches('/')
        );
        let response = reqwest::get(url).await?;
        if !response.status().is_success() {
            anyhow::bail!("Indexer returned HTTP {}", response.status());
        }
        Ok(response.json().await?)
    }

    /// Get pending rewards for this worker
    pub async fn get_pending_rewards(&self) -> Result<PendingRewards> {
        let (reward_pda, _) = self.derive_reward_pda(&self.pubkey());

        match self
            .rpc_client
            .get_account_with_commitment(&reward_pda, self.rpc_client.commitment())?
            .value
        {
            Some(account) => {
                let reward_data: RewardAccountData = decode_account(&account.data)
                    .map_err(|e| anyhow!("Failed to deserialize reward account: {}", e))?;

                Ok(PendingRewards {
                    pending: reward_data.pending_amount,
                    total_claimed: reward_data.total_claimed,
                })
            }
            None => {
                // Account doesn't exist yet
                Ok(PendingRewards {
                    pending: 0,
                    total_claimed: 0,
                })
            }
        }
    }

    fn claim_rewards_instruction(&self) -> Result<Instruction> {
        let (reward_pda, _) = self.derive_reward_pda(&self.pubkey());

        // Build claim instruction
        let data = anchor_sighash("claim_rewards").to_vec();

        let accounts = vec![
            AccountMeta::new_readonly(self.pubkey(), true), // claimant
            AccountMeta::new(Pubkey::new_from_array(cpi::derive_treasury_pda().0.to_bytes()), false),
            AccountMeta::new(reward_pda, false),
            AccountMeta::new(self.operator_token_account()?, false),
            AccountMeta::new(Pubkey::new_from_array(cpi::derive_fee_vault_pda().0.to_bytes()), false),
            AccountMeta::new_readonly(spl_token_program_id(), false),
        ];

        Ok(Instruction {
            program_id: self.rewards_id,
            accounts,
            data,
        })
    }

    /// Claim accumulated rewards
    pub async fn claim_rewards(&self) -> Result<u64> {
        let rewards = self.get_pending_rewards().await?;
        if rewards.pending == 0 {
            return Ok(0);
        }

        let instruction = self.claim_rewards_instruction()?;
        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        tracing::info!("Rewards claimed: {}", signature);

        Ok(rewards.pending)
    }

    fn update_worker_instruction(
        &self,
        modalities: Option<u8>,
        add_stake: Option<u64>,
    ) -> Result<Instruction> {
        // Build update instruction
        let mut data = anchor_sighash("update_worker").to_vec();

        // Encode optional modalities
        if let Some(m) = modalities {
            data.push(1); // Some
            data.push(m);
        } else {
            data.push(0); // None
        }

        // Encode optional stake
        if let Some(s) = add_stake {
            data.push(1); // Some
            data.extend_from_slice(&s.to_le_bytes());
        } else {
            data.push(0); // None
        }

        let accounts = self.stake_accounts(AccountMeta::new(self.pubkey(), true))?;

        Ok(Instruction {
            program_id: self.worker_registry_id,
            accounts,
            data,
        })
    }

    /// Update worker configuration
    pub async fn update_worker(
        &self,
        modalities: Option<u8>,
        add_stake: Option<u64>,
    ) -> Result<String> {
        let instruction = self.update_worker_instruction(modalities, add_stake)?;
        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        Ok(signature.to_string())
    }

    /// Request stake withdrawal
    pub async fn request_unstake(&self, amount: u64) -> Result<String> {
        let (worker_pda, _) = self.derive_worker_pda(&self.pubkey());

        // Build unstake instruction
        let mut data = anchor_sighash("request_unstake").to_vec();
        data.extend_from_slice(&amount.to_le_bytes());

        let accounts = vec![
            AccountMeta::new(self.pubkey(), true),
            AccountMeta::new(worker_pda, false),
        ];

        let instruction = Instruction {
            program_id: self.worker_registry_id,
            accounts,
            data,
        };

        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        Ok(signature.to_string())
    }

    fn withdraw_stake_instruction(&self) -> Result<Instruction> {
        // Build withdraw instruction
        let data = anchor_sighash("withdraw_stake").to_vec();

        let accounts = self.stake_accounts(AccountMeta::new_readonly(self.pubkey(), true))?;

        Ok(Instruction {
            program_id: self.worker_registry_id,
            accounts,
            data,
        })
    }

    /// Withdraw unstaked tokens
    pub async fn withdraw_stake(&self) -> Result<u64> {
        let instruction = self.withdraw_stake_instruction()?;
        let amount = self.worker_account()?.pending_unstake;
        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        tracing::info!("Stake withdrawn: {}", signature);

        Ok(amount)
    }

    /// Submit a commit for a request
    pub async fn submit_commit(
        &self,
        request: &Pubkey,
        commitment: [u8; 32],
    ) -> Result<String> {
        let (worker_pda, _) = self.derive_worker_pda(&self.pubkey());
        let (commit_pda, _) = self.derive_commit_pda(request, &self.pubkey());

        // Build commit instruction
        // commit_result discriminator + commitment
        let mut data = anchor_sighash("commit_result").to_vec();
        data.extend_from_slice(&commitment);

        let accounts = vec![
            AccountMeta::new(self.pubkey(), true),     // operator
            AccountMeta::new(*request, false),          // request_account
            AccountMeta::new_readonly(worker_pda, false), // worker_account
            AccountMeta::new(commit_pda, false),        // commit_account
            AccountMeta::new_readonly(system_program::id(), false),
        ];

        let instruction = Instruction {
            program_id: self.marketplace_id,
            accounts,
            data,
        };

        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        tracing::info!("Commit submitted: {}", signature);

        Ok(signature.to_string())
    }

    /// Submit a reveal for a request
    pub async fn submit_reveal(
        &self,
        request: &Pubkey,
        verdict: u8,
        confidence: u8,
        detections_hash: [u8; 32],
        salt: [u8; 16],
        model: &Pubkey,
    ) -> Result<String> {
        let (commit_pda, _) = self.derive_commit_pda(request, &self.pubkey());
        let (reveal_pda, _) = self.derive_reveal_pda(request, &self.pubkey());

        // Build reveal instruction
        // reveal_result discriminator + verdict + confidence + detections_hash + salt
        let mut data = anchor_sighash("reveal_result").to_vec();
        data.push(verdict);
        data.push(confidence);
        data.extend_from_slice(&detections_hash);
        data.extend_from_slice(&salt);

        let accounts = vec![
            AccountMeta::new(self.pubkey(), true),     // operator
            AccountMeta::new(*request, false),          // request_account
            AccountMeta::new(commit_pda, false),        // commit_account
            AccountMeta::new(reveal_pda, false),        // reveal_account
            AccountMeta::new_readonly(*model, false),   // model_account
            AccountMeta::new_readonly(system_program::id(), false),
        ];

        let instruction = Instruction {
            program_id: self.marketplace_id,
            accounts,
            data,
        };

        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let tx = Transaction::new_signed_with_payer(
            &[instruction],
            Some(&self.pubkey()),
            &[&self.wallet],
            recent_blockhash,
        );

        let signature = self.rpc_client.send_and_confirm_transaction(&tx)?;
        tracing::info!("Reveal submitted: {}", signature);

        Ok(signature.to_string())
    }

    /// Get RPC client reference
    pub fn rpc(&self) -> &RpcClient {
        &self.rpc_client
    }

    /// Get current slot
    pub async fn get_slot(&self) -> Result<u64> {
        Ok(self.rpc_client.get_slot()?)
    }

    /// Get current timestamp (approximation based on slot)
    pub async fn get_timestamp(&self) -> Result<i64> {
        // For simplicity, just use current system time
        // In production, would parse clock sysvar for exact on-chain time
        Ok(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn poll_indexer(status: &str, body: &str) -> (Result<Vec<AvailableTask>>, String) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = Config {
            indexer_url: format!("http://{}", listener.local_addr().unwrap()),
            ..Config::default()
        };
        config.worker.modalities = vec!["image_authenticity".into(), "video_authenticity".into()];
        let client = DfpnClient {
            rpc_client: RpcClient::new_mock("succeeds"),
            wallet: Keypair::new(),
            config,
            worker_registry_id: Pubkey::default(),
            marketplace_id: Pubkey::default(),
            rewards_id: Pubkey::default(),
        };
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut lines = BufReader::new(&mut stream).lines();
            let request = lines.next_line().await.unwrap().unwrap();
            while !lines.next_line().await.unwrap().unwrap().is_empty() {}
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            request
        };
        tokio::join!(client.get_available_tasks(1), server)
    }

    #[tokio::test]
    async fn polls_open_requests_with_supported_bits() {
        // The indexer router test checks this fixture against its actual response.
        let body = include_str!("../../../tests/fixtures/requests.json");
        let (tasks, request) = poll_indexer("200 OK", body).await;
        let tasks = tasks.unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].request_id, "r1");
        assert_eq!(tasks[0].modalities, 1);
        assert_eq!(tasks[0].content_hash_bytes(), [0xab; 32]);
        assert_eq!(
            request,
            "GET /requests?status=Open&modalities=3&limit=1 HTTP/1.1"
        );
    }

    #[tokio::test]
    async fn polling_propagates_indexer_errors() {
        assert!(poll_indexer("400 Bad Request", "[]").await.0.is_err());
        assert!(poll_indexer("200 OK", "invalid").await.0.is_err());
        assert!(poll_indexer("200 OK", "[]").await.0.unwrap().is_empty());
    }

    #[test]
    fn missing_mint_rejects_token_instructions() {
        let mut client = test_client();
        client.config.dfpn_mint.clear();
        assert!(client.register_worker_instruction(1, 1).is_err());
        assert!(client.claim_rewards_instruction().is_err());
    }

    fn mock_account(client: &mut DfpnClient, owner: Pubkey, data: &[u8]) {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use solana_rpc_client_api::request::RpcRequest;

        let response = serde_json::json!({
            "context": {"slot": 1},
            "value": {
                "lamports": 1,
                "owner": owner.to_string(),
                "data": [STANDARD.encode(data), "base64"],
                "executable": false,
                "rentEpoch": 0
            }
        });
        client.rpc_client = RpcClient::new_mock_with_mocks(
            "succeeds",
            [(RpcRequest::GetAccountInfo, response)].into(),
        );
    }

    #[test]
    fn returns_pending_amounts_from_pre_transaction_accounts() {
        let mut client = test_client();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let registry = client.worker_registry_id;
        mock_account(&mut client, registry, &worker_account_bytes(&[0]));
        assert_eq!(runtime.block_on(client.withdraw_stake()).unwrap(), 10);

        let rewards = client.rewards_id;
        let mut data = vec![0; 8 + 32]; // discriminator and claimant
        data.extend_from_slice(&42u64.to_le_bytes());
        data.extend_from_slice(&[0; 8 + 8 + 1 + 16]); // total, timestamp, bump and padding
        mock_account(&mut client, rewards, &data);
        assert_eq!(runtime.block_on(client.claim_rewards()).unwrap(), 42);
    }

    #[test]
    fn claim_distinguishes_missing_reward_account_from_rpc_failure() {
        let mut client = test_client();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        assert_eq!(runtime.block_on(client.claim_rewards()).unwrap(), 0);
        client.rpc_client = RpcClient::new_mock("fails");
        assert!(runtime.block_on(client.claim_rewards()).is_err());
    }

    fn test_client() -> DfpnClient {
        DfpnClient {
            rpc_client: RpcClient::new_mock("succeeds"),
            wallet: Keypair::new(),
            config: Config {
                dfpn_mint: Pubkey::new_unique().to_string(),
                ..Config::default()
            },
            worker_registry_id: WORKER_REGISTRY_ID.parse().unwrap(),
            marketplace_id: ANALYSIS_MARKETPLACE_ID.parse().unwrap(),
            rewards_id: REWARDS_ID.parse().unwrap(),
        }
    }

    fn expected_ata(client: &DfpnClient) -> Pubkey {
        let mint: Pubkey = client.config.dfpn_mint.parse().unwrap();
        Pubkey::find_program_address(
            &[
                client.pubkey().as_ref(),
                "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
                    .parse::<Pubkey>()
                    .unwrap()
                    .as_ref(),
                mint.as_ref(),
            ],
            &"ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse::<Pubkey>()
                .unwrap(),
        )
        .0
    }

    fn check_stake(client: &DfpnClient, ix: Instruction, name: &str, args: &[u8]) {
        let program = "HmbTLCmaGvZhKnn1Zfa1JVnp7vkMV4DYVxPLWBVoN65L"
            .parse::<Pubkey>()
            .unwrap();
        let operator = client.pubkey();
        let worker = Pubkey::find_program_address(&[b"worker", operator.as_ref()], &program).0;
        let vault = Pubkey::find_program_address(&[b"stake_vault", b"worker"], &program).0;
        let mut accounts = vec![
            AccountMeta {
                pubkey: operator,
                is_signer: true,
                is_writable: name != "withdraw_stake",
            },
            AccountMeta::new(worker, false),
            AccountMeta::new(expected_ata(client), false),
            AccountMeta::new(vault, false),
            AccountMeta::new_readonly(spl_token_program_id(), false),
        ];
        if name == "register_worker" {
            accounts.push(AccountMeta::new_readonly(system_program::id(), false));
        }
        assert_eq!(ix.program_id, program);
        assert_eq!(ix.data, [anchor_sighash(name).as_slice(), args].concat());
        assert_eq!(ix.accounts, accounts);
    }

    #[test]
    fn register_worker_instruction() {
        let client = test_client();
        let ix = client.register_worker_instruction(256, 3).unwrap();
        check_stake(&client, ix, "register_worker", &[3, 0, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn update_worker_instruction() {
        let client = test_client();
        let ix = client.update_worker_instruction(Some(3), None).unwrap();
        check_stake(&client, ix, "update_worker", &[1, 3, 0]);
    }

    #[test]
    fn withdraw_stake_instruction() {
        let client = test_client();
        let ix = client.withdraw_stake_instruction().unwrap();
        check_stake(&client, ix, "withdraw_stake", &[]);
    }

    #[test]
    fn claim_rewards_instruction() {
        let client = test_client();
        let ix = client.claim_rewards_instruction().unwrap();
        let program = "4uQeVj5tqViQh7yWWGStvkEG1Zmhx6uasJtWCJziofM"
            .parse::<Pubkey>()
            .unwrap();
        let claimant = client.pubkey();
        let pda = |seeds: &[&[u8]]| Pubkey::find_program_address(seeds, &program).0;
        assert_eq!(ix.program_id, program);
        assert_eq!(ix.data, anchor_sighash("claim_rewards"));
        assert_eq!(
            ix.accounts,
            vec![
                AccountMeta::new_readonly(claimant, true),
                AccountMeta::new(pda(&[b"treasury"]), false),
                AccountMeta::new(pda(&[b"reward", claimant.as_ref()]), false),
                AccountMeta::new(expected_ata(&client), false),
                AccountMeta::new(pda(&[b"fee_vault"]), false),
                AccountMeta::new_readonly(spl_token_program_id(), false),
            ]
        );
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sighash_matches_anchor_for_every_instruction_the_worker_sends() {
        // Expected values: sha256("global:<name>")[..8], computed independently.
        let cases = [
            ("register_worker", "16fd17e1e61f06c0"),
            ("commit_result", "2d49e0de3043bfb9"),
            ("reveal_result", "fba51b5634ea85ad"),
            ("claim_rewards", "0490844774179750"),
            ("update_worker", "de0c5b8d7d077d74"),
            ("request_unstake", "2c9a6efda0ca3622"),
            ("withdraw_stake", "9908168a69b05742"),
        ];
        for (name, expected) in cases {
            assert_eq!(hex(&anchor_sighash(name)), expected, "{name}");
        }
    }

    #[test]
    fn worker_registry_id_matches_program() {
        assert_eq!(WORKER_REGISTRY_ID, "HmbTLCmaGvZhKnn1Zfa1JVnp7vkMV4DYVxPLWBVoN65L");
    }

    fn worker_account_bytes(status: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; 8]; // discriminator
        data.extend_from_slice(&[7u8; 32]); // operator
        data.extend_from_slice(&5_000u64.to_le_bytes()); // stake
        data.extend_from_slice(&4_200u32.to_le_bytes()); // reputation_score
        data.push(0b11); // supported_modalities
        data.extend_from_slice(&3u64.to_le_bytes()); // tasks_completed
        data.extend_from_slice(&1u64.to_le_bytes()); // tasks_failed
        data.extend_from_slice(&99u64.to_le_bytes()); // last_active_slot
        data.extend_from_slice(status);
        data.extend_from_slice(&10u64.to_le_bytes()); // pending_unstake
        data.extend_from_slice(&123u64.to_le_bytes()); // unstake_unlock_slot
        data.push(254); // bump
        data.extend_from_slice(&[0u8; 64]); // account padding
        data
    }

    #[test]
    fn decodes_padded_worker_account() {
        let w: WorkerAccountData = decode_account(&worker_account_bytes(&[0])).unwrap();
        assert_eq!(w.status, WorkerStatusData::Active);
        assert_eq!(w.stake, 5_000);
        assert_eq!(w.pending_unstake, 10);
        assert_eq!(w.bump, 254);
    }

    #[test]
    fn decodes_unbonding_status_with_inline_slot() {
        let mut status = vec![3u8];
        status.extend_from_slice(&777u64.to_le_bytes());
        let w: WorkerAccountData = decode_account(&worker_account_bytes(&status)).unwrap();
        assert_eq!(w.status, WorkerStatusData::Unbonding { unlock_slot: 777 });
        assert_eq!(w.pending_unstake, 10);
        assert_eq!(w.unstake_unlock_slot, 123);
    }
}
