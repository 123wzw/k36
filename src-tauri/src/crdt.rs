use anyhow::Result;
use yrs::{types::text::YText, Doc, Options, Transact, Update};
use uuid::Uuid;

pub struct CrdtManager {
    doc: Doc,
}

impl CrdtManager {
    pub fn new() -> Self {
        let doc = Doc::with_options(Options {
            guid: Uuid::new_v4().as_u128(),
            ..Default::default()
        });

        Self { doc }
    }

    pub fn new_with_client_id(client_id: u64) -> Self {
        let mut options = Options::default();
        options.client_id = client_id;
        
        Self {
            doc: Doc::with_options(options),
        }
    }

    pub fn get_or_create_text(&self, name: &str) -> YText {
        self.doc.get_or_insert_text(name)
    }

    pub fn encode_state_as_update(&self) -> Vec<u8> {
        let txn = self.doc.transact();
        txn.encode_state_as_update_v1(&[]).unwrap_or_default()
    }

    pub fn apply_update(&mut self, update: &[u8]) -> Result<()> {
        let mut txn = self.doc.transact_mut();
        let update = Update::decode_v1(update)?;
        txn.apply_update(update);
        Ok(())
    }

    pub fn merge_updates(update1: &[u8], update2: &[u8]) -> Result<Vec<u8>> {
        let u1 = Update::decode_v1(update1)?;
        let u2 = Update::decode_v1(update2)?;
        let merged = Update::merge_updates([u1, u2]);
        Ok(merged.encode_v1())
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    pub fn doc_mut(&mut self) -> &mut Doc {
        &mut self.doc
    }
}

impl Default for CrdtManager {
    fn default() -> Self {
        Self::new()
    }
}
