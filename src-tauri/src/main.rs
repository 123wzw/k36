#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;
mod crdt;
mod p2p;

use db::Database;
use p2p::{deserialize_message, NetworkCommand, SyncMessage, SyncNote};
use libp2p::{
    gossipsub::Event as GossipsubEvent,
    mdns::Event as MdnsEvent,
    swarm::SwarmEvent,
};
use p2p::AppBehaviourEvent;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Manager;
use tokio::sync::Mutex;

#[derive(Clone, Serialize, Deserialize)]
struct NoteResponse {
    id: String,
    title: String,
    content: String,
    version: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct NoteListItemResponse {
    id: String,
    title: String,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct NoteVersionInfoResponse {
    id: String,
    note_id: String,
    version: i64,
    title: String,
    created_at: String,
    message: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct NoteVersionResponse {
    id: String,
    note_id: String,
    version: i64,
    title: String,
    content: String,
    snapshot: String,
    created_at: String,
    message: String,
}

#[derive(Clone)]
struct AppState {
    db: Arc<Mutex<Database>>,
    peer_id: Arc<str>,
    peer_count: Arc<Mutex<usize>>,
    network_tx: Arc<Mutex<Option<p2p::mpsc::Sender<NetworkCommand>>>>,
}

#[tauri::command]
async fn create_note(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let mut db = state.db.lock().await;
    db.create_note().map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_note(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<NoteResponse, String> {
    let db = state.db.lock().await;
    let note = db.get_note(&id).map_err(|e| e.to_string())?;
    
    match note {
        Some(n) => Ok(NoteResponse {
            id: n.id,
            title: n.title,
            content: base64::encode(n.content),
            version: n.version,
            created_at: n.created_at.to_rfc3339(),
            updated_at: n.updated_at.to_rfc3339(),
        }),
        None => Err("Note not found".to_string()),
    }
}

#[tauri::command]
async fn update_note(
    id: String,
    title: String,
    content: String,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let content_bytes = base64::decode(&content).map_err(|e| e.to_string())?;
    
    let mut db = state.db.lock().await;
    db.update_note(&id, &title, &content_bytes)
        .map_err(|e| e.to_string())?;

    let note = db.get_note(&id).map_err(|e| e.to_string())?;
    
    if let Some(n) = note {
        use chrono::Utc;
        let timestamp = Utc::now().timestamp_millis();
        
        let mut sync_msg = SyncMessage::NoteUpdate {
            note_id: n.id.clone(),
            title: n.title.clone(),
            content: n.content.clone(),
            version: n.version,
            sender_id: state.peer_id.to_string(),
            checksum: Vec::new(),
            timestamp,
        };
        
        let checksum = sync_msg.compute_checksum();
        
        sync_msg = match sync_msg {
            SyncMessage::NoteUpdate { note_id, title, content, version, sender_id, timestamp, .. } => {
                SyncMessage::NoteUpdate {
                    note_id,
                    title,
                    content,
                    version,
                    sender_id,
                    checksum,
                    timestamp,
                }
            }
            _ => sync_msg,
        };

        if let Some(tx) = &*state.network_tx.lock().await {
            let _ = tx.send(NetworkCommand::Broadcast(sync_msg)).await;
        }
        
        app_handle.emit_all("note-updated", &n.id).map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[tauri::command]
async fn delete_note(id: String, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let mut db = state.db.lock().await;
    db.delete_note(&id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_note_versions(
    note_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<NoteVersionInfoResponse>, String> {
    let db = state.db.lock().await;
    let versions = db.get_note_versions(&note_id).map_err(|e| e.to_string())?;
    
    Ok(versions
        .into_iter()
        .map(|v| NoteVersionInfoResponse {
            id: v.id,
            note_id: v.note_id,
            version: v.version,
            title: v.title,
            created_at: v.created_at.to_rfc3339(),
            message: v.message,
        })
        .collect())
}

#[tauri::command]
async fn get_note_version_snapshot(
    note_id: String,
    version: i64,
    state: tauri::State<'_, AppState>,
) -> Result<NoteVersionResponse, String> {
    let db = state.db.lock().await;
    let snapshot = db.get_note_version_snapshot(&note_id, version).map_err(|e| e.to_string())?;
    
    match snapshot {
        Some(v) => Ok(NoteVersionResponse {
            id: v.id,
            note_id: v.note_id,
            version: v.version,
            title: v.title,
            content: base64::encode(v.content),
            snapshot: base64::encode(v.snapshot),
            created_at: v.created_at.to_rfc3339(),
            message: v.message,
        }),
        None => Err("Version not found".to_string()),
    }
}

#[tauri::command]
async fn restore_note_version(
    note_id: String,
    version: i64,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let mut db = state.db.lock().await;
    db.restore_version(&note_id, version).map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_notes(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<NoteListItemResponse>, String> {
    let db = state.db.lock().await;
    let notes = db.list_notes().map_err(|e| e.to_string())?;
    
    Ok(notes
        .into_iter()
        .map(|n| NoteListItemResponse {
            id: n.id,
            title: n.title,
            created_at: n.created_at.to_rfc3339(),
            updated_at: n.updated_at.to_rfc3339(),
        })
        .collect())
}

#[tauri::command]
async fn get_network_status(state: tauri::State<'_, AppState>) -> Result<NetworkStatus, String> {
    let peer_count = state.peer_count.lock().await;
    Ok(NetworkStatus {
        connected: *peer_count > 0,
        peer_count: *peer_count,
    })
}

#[derive(Serialize, Deserialize)]
struct NetworkStatus {
    connected: bool,
    peer_count: usize,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let app_dir = tauri::api::path::app_data_dir(&tauri::Config::default())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    std::fs::create_dir_all(&app_dir)?;
    let db_path = app_dir.join("notes.db");

    let db = Database::new(db_path)?;
    let db = Arc::new(Mutex::new(db));

    let (network, network_tx) = p2p::P2PNetwork::new().await?;
    let peer_id = network.local_peer_id.to_string();
    let peer_id_clone = peer_id.clone();

    let network_tx = Arc::new(Mutex::new(Some(network_tx)));
    let network_tx_for_state = network_tx.clone();

    let peer_count = Arc::new(Mutex::new(0usize));
    let peer_count_clone = peer_count.clone();
    let db_clone = db.clone();

    tokio::spawn(async move {
        run_network(network, peer_count_clone, db_clone, peer_id_clone).await;
    });

    let state = AppState {
        db,
        peer_id: peer_id.into(),
        peer_count,
        network_tx: network_tx_for_state,
    };

    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            create_note,
            get_note,
            update_note,
            delete_note,
            list_notes,
            get_network_status,
            get_note_versions,
            get_note_version_snapshot,
            restore_note_version,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");

    Ok(())
}

async fn run_network(
    mut network: p2p::P2PNetwork,
    peer_count: Arc<Mutex<usize>>,
    db: Arc<Mutex<Database>>,
    local_peer_id: String,
) {
    if network.start_listening().is_ok() {
        use chrono::Utc;
        let hello_msg = SyncMessage::FullSyncRequest {
            sender_id: local_peer_id.clone(),
            timestamp: Utc::now().timestamp_millis(),
        };
        let _ = network.broadcast_message(&hello_msg);
    }

    loop {
        tokio::select! {
            Some(cmd) = network.command_rx.recv() => {
                match cmd {
                    NetworkCommand::Broadcast(msg) => {
                        let _ = network.broadcast_message(&msg);
                    }
                }
            }
            event = network.swarm.select_next_some() => {
                handle_network_event(event, &peer_count, &db, &local_peer_id, &mut network).await;
            }
        }
    }
}

async fn handle_network_event(
    event: SwarmEvent<AppBehaviourEvent>,
    peer_count: &Arc<Mutex<usize>>,
    db: &Arc<Mutex<Database>>,
    local_peer_id: &str,
    network: &mut p2p::P2PNetwork,
) {
    match event {
        SwarmEvent::Behaviour(AppBehaviourEvent::Mdns(MdnsEvent::Discovered(peers))) => {
            for (peer, addr) in peers {
                let _ = network.dial_peer(peer, addr);
            }
            let count = network.swarm.connected_peers().count();
            *peer_count.lock().await = count;
        }
        SwarmEvent::Behaviour(AppBehaviourEvent::Mdns(MdnsEvent::Expired(_))) => {
            let count = network.swarm.connected_peers().count();
            *peer_count.lock().await = count;
        }
        SwarmEvent::Behaviour(AppBehaviourEvent::Gossipsub(GossipsubEvent::Message {
            message,
            ..
        })) => {
            if let Ok(sync_msg) = deserialize_message(&message.data) {
                if !sync_msg.verify_checksum() {
                    tracing::warn!("Received message with invalid checksum");
                    return;
                }

                match sync_msg {
                    SyncMessage::NoteUpdate {
                        note_id,
                        title,
                        content,
                        version,
                        sender_id,
                        checksum,
                        ..
                    } => {
                        if sender_id != local_peer_id {
                            let mut db = db.lock().await;
                            use chrono::Utc;
                            use db::Note;
                            
                            let note = Note {
                                id: note_id.clone(),
                                title,
                                content,
                                version,
                                created_at: Utc::now(),
                                updated_at: Utc::now(),
                            };
                            
                            match db.merge_note_from_peer(note, &checksum) {
                                Ok(true) => {
                                    tracing::info!("Merged note update from peer: {}", note_id);
                                }
                                Ok(false) => {}
                                Err(e) => {
                                    tracing::error!("Failed to merge note: {}", e);
                                }
                            }
                        }
                    }
                    SyncMessage::FullSyncRequest { sender_id, .. } => {
                        if sender_id != local_peer_id {
                            let db = db.lock().await;
                            if let Ok(notes) = db.get_all_notes_for_sync() {
                                use chrono::Utc;
                                
                                let sync_notes: Vec<SyncNote> = notes
                                    .into_iter()
                                    .map(|(n, checksum)| SyncNote {
                                        id: n.id,
                                        title: n.title,
                                        content: n.content,
                                        version: n.version,
                                        created_at: n.created_at.to_rfc3339(),
                                        updated_at: n.updated_at.to_rfc3339(),
                                        checksum,
                                    })
                                    .collect();
                                
                                let response = SyncMessage::FullSyncResponse {
                                    notes: sync_notes,
                                    sender_id: local_peer_id.to_string(),
                                    timestamp: Utc::now().timestamp_millis(),
                                };
                                
                                let _ = network.broadcast_message(&response);
                            }
                        }
                    }
                    SyncMessage::FullSyncResponse { notes, sender_id, .. } => {
                        if sender_id != local_peer_id {
                            let mut db = db.lock().await;
                            let mut merged_count = 0;
                            
                            for sync_note in notes {
                                use chrono::{DateTime, Utc};
                                use db::Note;
                                
                                let note = Note {
                                    id: sync_note.id,
                                    title: sync_note.title,
                                    content: sync_note.content,
                                    version: sync_note.version,
                                    created_at: DateTime::parse_from_rfc3339(&sync_note.created_at)
                                        .map(|dt| dt.with_timezone(&Utc))
                                        .unwrap_or_else(|_| Utc::now()),
                                    updated_at: DateTime::parse_from_rfc3339(&sync_note.updated_at)
                                        .map(|dt| dt.with_timezone(&Utc))
                                        .unwrap_or_else(|_| Utc::now()),
                                };
                                
                                if let Ok(true) = db.merge_note_from_peer(note, &sync_note.checksum) {
                                    merged_count += 1;
                                }
                            }
                            
                            if merged_count > 0 {
                                tracing::info!("Merged {} notes from full sync", merged_count);
                            }
                        }
                    }
                }
            }
        }
        SwarmEvent::ConnectionEstablished { .. } => {
            let count = network.swarm.connected_peers().count();
            *peer_count.lock().await = count;
        }
        SwarmEvent::ConnectionClosed { .. } => {
            let count = network.swarm.connected_peers().count();
            *peer_count.lock().await = count;
        }
        _ => {}
    }
}
