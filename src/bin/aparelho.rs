//! Aparelho embarcado simulado (interface BLUE TELEMATICS, lado Bluetooth).
//!
//! Finge ser o rastreador instalado em cada máquina da frente. Abre uma porta
//! TCP por equipamento (TCP no lugar do Bluetooth SPP por enquanto) e, em cada
//! conexão, fala o protocolo do manual:
//!
//!   1. envia `AT+BT_SEED=...` (chave aleatória);
//!   2. recebe `AT+BT_AUTH=...` e responde `AT+BT_AUTH_OK`;
//!   3. recebe `AT+BT_COD_USER=...` e responde `AT+BT_COD_USER_OK=...`;
//!   4. ao receber `AT_BT_PRM_START`, passa a disparar o frame de tempo real
//!      `AT+BT_PRM=<HEX> <checksum>` a cada `--intervalo` segundos.
//!
//! IMPORTANTE: a autenticação é SIMULADA (aceita qualquer AUTH). NÃO há o
//! cálculo real da contra-chave (chave de empresa do fabricante) — isso é
//! segredo do fabricante e está fora do escopo. O foco é o frame de DADOS.
//!
//! Todas as três máquinas usam o MESMO frame; a diferença é que os campos de
//! cana (corte de base, picador, extrator, elevador, piloto) só vêm
//! preenchidos na colhedora — nas demais ficam zerados, como no equipamento
//! real.

use ctt_nuvem::frame;
use ctt_nuvem::simulador::Maquina;
use ctt_nuvem::sinais::Tipo;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
struct Config {
    intervalo_s: u64,
    quedas: bool,
}

impl Config {
    fn da_linha_de_comando() -> Self {
        let mut cfg = Config { intervalo_s: 1, quedas: false };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--intervalo" => {
                    if let Some(v) = args.next() {
                        if let Ok(n) = v.parse() {
                            cfg.intervalo_s = n;
                        }
                    }
                }
                "--quedas" => cfg.quedas = true,
                _ => {}
            }
        }
        cfg
    }
}

struct Perfil {
    codigo: &'static str,
    tipo: Tipo,
    porta: u16,
}

fn frota() -> Vec<Perfil> {
    vec![
        Perfil { codigo: "CL-01", tipo: Tipo::Colhedora, porta: 9001 },
        Perfil { codigo: "TB-01", tipo: Tipo::Transbordo, porta: 9002 },
        Perfil { codigo: "CA-01", tipo: Tipo::Caminhao, porta: 9003 },
    ]
}

/// Lê linhas da conexão até achar uma que satisfaça `cond`, respondendo o que a
/// função devolver. Devolve false se a conexão cair antes.
fn espera<F>(leitor: &mut impl BufRead, escrita: &mut TcpStream, mut cond: F) -> bool
where
    F: FnMut(&str) -> Option<Option<String>>,
{
    let mut linha = String::new();
    loop {
        linha.clear();
        match leitor.read_line(&mut linha) {
            Ok(0) | Err(_) => return false,
            Ok(_) => {}
        }
        let cmd = linha.trim();
        if cmd.is_empty() {
            continue;
        }
        if let Some(resposta) = cond(cmd) {
            if let Some(txt) = resposta {
                if write!(escrita, "{txt}\r\n").is_err() {
                    return false;
                }
            }
            return true;
        }
    }
}

fn atender(stream: TcpStream, maquina: Arc<Mutex<Maquina>>, cfg: Config, codigo: &str) {
    println!("[{codigo}] dispositivo (bordo) conectado");
    let mut escrita = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut leitor = BufReader::new(stream);

    // 1. Interface informa a seed (aleatória). (Sem cálculo real de contra-chave.)
    let seed = {
        let mut m = maquina.lock().unwrap();
        m.seed_hex()
    };
    if write!(escrita, "AT+BT_SEED={seed}\r\n").is_err() {
        return;
    }
    // 2. Espera AUTH (aceita qualquer: autenticação apenas simulada).
    if !espera(&mut leitor, &mut escrita, |c| {
        c.starts_with("AT+BT_AUTH=").then(|| Some("AT+BT_AUTH_OK".to_string()))
    }) {
        return;
    }
    // 3. Espera o código de usuário.
    if !espera(&mut leitor, &mut escrita, |c| {
        c.strip_prefix("AT+BT_COD_USER=")
            .map(|v| Some(format!("AT+BT_COD_USER_OK={v}")))
    }) {
        return;
    }
    // 4. Espera o start dos frames de tempo real.
    if !espera(&mut leitor, &mut escrita, |c| {
        (c == "AT_BT_PRM_START").then_some(None)
    }) {
        return;
    }
    println!("[{codigo}] autenticado · disparando frames de tempo real");

    let mut enviadas = 0u32;
    loop {
        let linha = {
            let mut m = maquina.lock().unwrap();
            let s = m.proxima(cfg.intervalo_s as f64);
            frame::encode(&s)
        };
        if write!(escrita, "{linha}\r\n").is_err() {
            println!("[{codigo}] dispositivo desconectou");
            return;
        }
        enviadas += 1;
        if cfg.quedas && enviadas % 8 == 0 {
            println!("[{codigo}] simulando queda de conexão");
            return;
        }
        thread::sleep(Duration::from_secs(cfg.intervalo_s.max(1)));
    }
}

fn servir(perfil: Perfil, cfg: Config) {
    let listener = TcpListener::bind(("127.0.0.1", perfil.porta))
        .unwrap_or_else(|e| panic!("não consegui abrir a porta {}: {e}", perfil.porta));
    println!("  {} ({}) em 127.0.0.1:{}", perfil.codigo, perfil.tipo.rotulo(), perfil.porta);
    let maquina = Arc::new(Mutex::new(Maquina::nova(perfil.tipo)));
    for conexao in listener.incoming() {
        match conexao {
            Ok(stream) => {
                let maquina = Arc::clone(&maquina);
                let cfg = cfg.clone();
                let codigo = perfil.codigo;
                thread::spawn(move || atender(stream, maquina, cfg, codigo));
            }
            Err(erro) => eprintln!("[{}] erro ao aceitar conexão: {erro}", perfil.codigo),
        }
    }
}

fn main() {
    let cfg = Config::da_linha_de_comando();
    println!("Aparelhos da frente (interface BLUE TELEMATICS, via TCP)");
    println!("Frame real do manual · intervalo {}s · quedas {}", cfg.intervalo_s, cfg.quedas);
    println!("Equipamentos:");
    let mut threads = Vec::new();
    for perfil in frota() {
        let cfg = cfg.clone();
        threads.push(thread::spawn(move || servir(perfil, cfg)));
    }
    for t in threads {
        let _ = t.join();
    }
}
