//! Bordo: o tablet concentrador (em Rust, no laboratório).
//!
//! Abre uma conexão por equipamento (TCP, no lugar do Bluetooth por enquanto),
//! faz o handshake do manual como "dispositivo" e passa a receber o frame de
//! tempo real `AT+BT_PRM=...`. Decodifica cada frame em sinais crus, monta o
//! envelope JSON, guarda numa fila SQLite e envia em lote ao ORDS. Só apaga da
//! fila depois do `2xx`; cada leitura tem um `uuid`, então reenvio não duplica
//! (o ORDS faz MERGE por id).
//!
//! Handshake (lado dispositivo): recebe `AT+BT_SEED`, responde `AT+BT_AUTH`
//! (contra-chave STUB — sem o cálculo real da chave de empresa), informa
//! `AT+BT_COD_USER` e envia `AT_BT_PRM_START`. A partir daí decodifica frames.
//!
//! Regra do projeto: só enfileira/envia quando o equipamento está EM OPERAÇÃO
//! (motor ligado).

use chrono::Local;
use ctt_nuvem::frame;
use ctt_nuvem::sinais::Tipo;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

type Resultado<T> = std::result::Result<T, Box<dyn Error>>;

const ORDS: &str = "http://localhost:8080/ords/ctt/telemetria/lote";
const LOTE_MAX: i64 = 50;
/// Contra-chave STUB (NÃO é o cálculo real da chave de empresa do fabricante).
const AUTH_STUB: &str = "0000000000000000";
const COD_USER: &str = "0000000000000001";

struct Equipamento {
    codigo: &'static str,
    endereco: &'static str,
}

const FROTA: &[Equipamento] = &[
    Equipamento { codigo: "CL-01", endereco: "127.0.0.1:9001" },
    Equipamento { codigo: "TB-01", endereco: "127.0.0.1:9002" },
    Equipamento { codigo: "CA-01", endereco: "127.0.0.1:9003" },
];

/// Lê linhas até uma começar com `prefixo`. Devolve a linha achada, ou None se
/// a conexão cair antes.
fn le_ate(leitor: &mut impl BufRead, prefixo: &str) -> Option<String> {
    let mut linha = String::new();
    loop {
        linha.clear();
        match leitor.read_line(&mut linha) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        let t = linha.trim();
        if t.starts_with(prefixo) {
            return Some(t.to_string());
        }
    }
}

/// Lê um equipamento: conecta, faz o handshake e recebe frames. Reconecta
/// sozinho se a conexão cair.
fn le_equipamento(eq: &'static Equipamento, tx: Sender<Value>) {
    let tipo = Tipo::do_codigo(eq.codigo);
    loop {
        match TcpStream::connect(eq.endereco) {
            Ok(stream) => {
                println!("[{}] conectado em {}", eq.codigo, eq.endereco);
                let mut escrita = match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                };
                let mut leitor = BufReader::new(stream);

                // Handshake (lado dispositivo).
                if le_ate(&mut leitor, "AT+BT_SEED=").is_none() {
                    continue;
                }
                let ok = write!(escrita, "AT+BT_AUTH={AUTH_STUB}\r\n").is_ok()
                    && le_ate(&mut leitor, "AT+BT_AUTH_OK").is_some()
                    && write!(escrita, "AT+BT_COD_USER={COD_USER}\r\n").is_ok()
                    && le_ate(&mut leitor, "AT+BT_COD_USER_OK").is_some()
                    && write!(escrita, "AT_BT_PRM_START\r\n").is_ok();
                if !ok {
                    eprintln!("[{}] handshake falhou; tentando de novo", eq.codigo);
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
                println!("[{}] autenticado · recebendo frames", eq.codigo);

                // Recepção dos frames de tempo real.
                let mut linha = String::new();
                loop {
                    linha.clear();
                    match leitor.read_line(&mut linha) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let t = linha.trim();
                    if !t.starts_with(frame::PREFIXO) {
                        continue;
                    }
                    let sinais = match frame::decode(t) {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[{}] frame descartado: {e}", eq.codigo);
                            continue;
                        }
                    };
                    // Só grava/envia quando EM OPERAÇÃO (motor ligado).
                    if !sinais.em_operacao() {
                        continue;
                    }
                    let envelope = json!({
                        "id": uuid::Uuid::new_v4().to_string(),
                        "equipamento": eq.codigo,
                        "tipo": "leitura",
                        "instante": Local::now().to_rfc3339(),
                        "gateway": "tablet-ctt",
                        "carga": sinais.to_carga(tipo),
                    });
                    if tx.send(envelope).is_err() {
                        return;
                    }
                }
                eprintln!("[{}] conexão caiu; reconectando em 2 s", eq.codigo);
            }
            Err(_) => eprintln!("[{}] aparelho fora do ar; tentando em 2 s", eq.codigo),
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn pendentes(db: &Connection) -> i64 {
    db.query_row("SELECT COUNT(*) FROM fila", [], |r| r.get(0)).unwrap_or(0)
}

/// Tenta enviar um lote ao ORDS. Só apaga da fila no `2xx`.
fn enviar_lote(db: &Connection) {
    let mut st = match db.prepare("SELECT seq, envelope FROM fila ORDER BY seq LIMIT ?") {
        Ok(s) => s,
        Err(_) => return,
    };
    let linhas: Vec<(i64, String)> = match st.query_map([LOTE_MAX], |r| Ok((r.get(0)?, r.get(1)?))) {
        Ok(it) => it.filter_map(std::result::Result::ok).collect(),
        Err(_) => return,
    };
    if linhas.is_empty() {
        return;
    }
    let lote: Vec<Value> = linhas
        .iter()
        .filter_map(|(_, e)| serde_json::from_str(e).ok())
        .collect();
    let corpo = Value::Array(lote).to_string();

    match ureq::post(ORDS)
        .set("Content-Type", "application/json")
        .send_string(&corpo)
    {
        Ok(_) => {
            for (seq, _) in &linhas {
                let _ = db.execute("DELETE FROM fila WHERE seq = ?", [seq]);
            }
            println!("enviadas {} leitura(s) ao ORDS · pendentes {}", linhas.len(), pendentes(db));
        }
        Err(ureq::Error::Status(code, _)) => {
            eprintln!("ORDS respondeu {code}; segura na fila e tenta de novo");
        }
        Err(e) => {
            eprintln!("sem nuvem ({e}); segura na fila ({} pendentes)", pendentes(db));
        }
    }
}

/// Dono do SQLite: grava as leituras que chegam e esvazia a fila na nuvem.
fn roda_banco(rx: Receiver<Value>) -> Resultado<()> {
    let db = Connection::open("bordo.sqlite")?;
    db.execute(
        "CREATE TABLE IF NOT EXISTS fila (seq INTEGER PRIMARY KEY AUTOINCREMENT, uuid TEXT NOT NULL, envelope TEXT NOT NULL)",
        [],
    )?;
    println!("Fila: bordo.sqlite ({} pendentes ao iniciar)", pendentes(&db));
    loop {
        match rx.recv_timeout(Duration::from_millis(800)) {
            Ok(envelope) => {
                let uuid = envelope["id"].as_str().unwrap_or("");
                let _ = db.execute(
                    "INSERT INTO fila (uuid, envelope) VALUES (?, ?)",
                    params![uuid, envelope.to_string()],
                );
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        enviar_lote(&db);
    }
    Ok(())
}

fn main() {
    let (tx, rx) = mpsc::channel();
    for eq in FROTA {
        let tx = tx.clone();
        thread::spawn(move || le_equipamento(eq, tx));
    }
    drop(tx);
    println!("Bordo concentrador · {} equipamentos → {}", FROTA.len(), ORDS);
    if let Err(e) = roda_banco(rx) {
        eprintln!("erro no banco: {e}");
    }
}
