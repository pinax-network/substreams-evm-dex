use dex_venue_swaps::eth::{Block, Log, TransactionReceipt, TransactionTrace, TransactionTraceStatus};
use serde_json::Value;
use substreams::Hex;

pub fn bytes(v: &Value) -> Vec<u8> {
    Hex::decode(v.as_str().unwrap()).unwrap()
}

pub fn receipt(v: &Value) -> Block {
    let logs = v["logs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| Log {
            block_index: l["block_index"].as_u64().unwrap().try_into().unwrap(),
            address: bytes(&l["address"]),
            topics: l["topics"].as_array().unwrap().iter().map(bytes).collect(),
            data: bytes(&l["data"]),
            ..Default::default()
        })
        .collect();
    Block {
        number: v["number"].as_u64().unwrap(),
        hash: bytes(&v["hash"]),
        transaction_traces: vec![TransactionTrace {
            status: TransactionTraceStatus::Succeeded.into(),
            hash: bytes(&v["tx_hash"]),
            from: v.get("tx_from").map(bytes).unwrap_or_default(),
            receipt: TransactionReceipt { logs, ..Default::default() }.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub fn logs(block: &mut Block) -> &mut Vec<Log> {
    &mut block.transaction_traces[0].receipt.as_option_mut().unwrap().logs
}
