//! CTV / InstantSettlement verifier tests.

#![cfg(feature = "ctv")]

use blvm_mesh::payment_proof::PaymentProof;
use blvm_mesh::test_support::TestNodeAPI;
use blvm_mesh::verifier::PaymentVerifier;
use blvm_protocol::payment::{CovenantProof, TemplateOutput, TransactionTemplate};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn covenant_bytes(payment_request_id: &str) -> Vec<u8> {
    let proof = CovenantProof {
        template_hash: [0x11u8; 32],
        transaction_template: TransactionTemplate {
            version: 2,
            inputs: vec![],
            outputs: vec![TemplateOutput {
                value: 50_000,
                script_pubkey: vec![0x51],
            }],
            lock_time: 0,
        },
        payment_request_id: payment_request_id.to_string(),
        created_at: now(),
        signature: None,
    };
    bincode::serialize(&proof).unwrap()
}

fn instant(covenant_proof: Vec<u8>, amount_sats: u64, timestamp: u64) -> PaymentProof {
    PaymentProof::InstantSettlement {
        covenant_proof,
        output_index: 0,
        merkle_proof: vec![],
        amount_sats,
        timestamp,
        funding_txid: [0x22u8; 32],
        funding_vout: 0,
    }
}

#[tokio::test]
async fn instant_settlement_covenant_stays_fail_closed() {
    let verifier = PaymentVerifier::new(Arc::new(TestNodeAPI::default()));
    let payment = instant(covenant_bytes("pay-1"), 50_000, now());

    let result = verifier.verify(&payment).await.unwrap();
    assert!(!result.verified);
    assert_eq!(
        result.error.as_deref(),
        Some("covenant proof is not a funded CTV output")
    );
}

#[tokio::test]
async fn instant_settlement_wrong_amount_rejected() {
    let verifier = PaymentVerifier::new(Arc::new(TestNodeAPI::default()));
    let payment = instant(vec![1, 2, 3, 4], 1, 1);

    assert!(!verifier.verify(&payment).await.unwrap().verified);
}

#[tokio::test]
async fn instant_settlement_accepts_when_the_payment_module_verifies() {
    let response = serde_json::to_vec(&serde_json::json!({
        "verified": true,
        "reason": null
    }))
    .unwrap();
    let verifier = PaymentVerifier::new(Arc::new(TestNodeAPI::with_payment_module_response(
        response,
    )));
    let payment = instant(covenant_bytes("pay-1"), 50_000, now());
    let result = verifier.verify(&payment).await.unwrap();
    assert!(result.verified);
    assert_eq!(result.amount, 50_000);
}

#[test]
fn old_instant_settlement_without_funding_fields_fails_decode() {
    #[derive(Serialize, Deserialize)]
    enum OldPaymentProof {
        Lightning {
            invoice: String,
            preimage: [u8; 32],
            amount_msats: u64,
            timestamp: u64,
            expires_at: u64,
        },
        OnChainSettlement {
            payment_request_id: String,
            tx_hash: [u8; 32],
            amount_sats: u64,
            timestamp: u64,
        },
        InstantSettlement {
            covenant_proof: Vec<u8>,
            output_index: u32,
            merkle_proof: Vec<[u8; 32]>,
            amount_sats: u64,
            timestamp: u64,
        },
    }

    let old = OldPaymentProof::InstantSettlement {
        covenant_proof: vec![1, 2, 3],
        output_index: 0,
        merkle_proof: vec![],
        amount_sats: 1,
        timestamp: 1,
    };
    let bytes = bincode::serialize(&old).unwrap();
    assert!(bincode::deserialize::<PaymentProof>(&bytes).is_err());
}
