//! Aparelho simulado sobre uma PORTA SERIAL — para o teste notebook <-> celular
//! por Bluetooth. No Windows, pareie o celular, crie uma porta COM Bluetooth de
//! ENTRADA (SPP server) e rode este programa apontando para essa COM. O celular
//! (app Tablet CTT) conecta nessa porta por Bluetooth e recebe o frame real.
//!
//! Papel: é o DISPOSITIVO (rastreador). Fala o mesmo protocolo do `aparelho`
//! (TCP), só que pela serial:
//!   1. envia `AT+BT_SEED=...` (reenvia a cada ~1,5 s até o celular responder);
//!   2. recebe `AT+BT_AUTH=...` e responde `AT+BT_AUTH_OK`;
//!   3. recebe `AT+BT_COD_USER=...` e responde `AT+BT_COD_USER_OK=...`;
//!   4. ao receber `AT_BT_PRM_START`, dispara `AT+BT_PRM=<HEX>` a cada intervalo.
//!
//! Autenticação SIMULADA (aceita qualquer AUTH). Sem o cálculo da chave de
//! empresa do fabricante (segredo, fora de escopo).
//!
//! Uso:
//!   aparelho_serial --porta COM5 [--codigo CL-01] [--intervalo 1]

use ctt_nuvem::frame;
use ctt_nuvem::simulador::Maquina;
use ctt_nuvem::sinais::Tipo;
use serialport::SerialPort;
use std::io::ErrorKind;
use std::thread;
use std::time::{Duration, Instant};

struct Config {
    porta: String,
    codigo: String,
    intervalo_s: u64,
}

fn config() -> Config {
    let mut cfg = Config { porta: String::new(), codigo: "CL-01".to_string(), intervalo_s: 1 };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--porta" => cfg.porta = args.next().unwrap_or_default(),
            "--codigo" => cfg.codigo = args.next().unwrap_or_else(|| "CL-01".to_string()),
            "--intervalo" => {
                if let Some(v) = args.next() {
                    if let Ok(n) = v.parse() {
                        cfg.intervalo_s = n;
                    }
                }
            }
            _ => {}
        }
    }
    cfg
}

/// Lê uma linha (terminada em \n) até o prazo. Devolve None se estourar o prazo
/// sem dados, ou em erro de conexão.
fn ler_linha(porta: &mut dyn SerialPort, prazo: Instant) -> Option<String> {
    let mut linha = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match porta.read(&mut byte) {
            Ok(0) => {
                if Instant::now() >= prazo && linha.is_empty() {
                    return None;
                }
            }
            Ok(_) => {
                let c = byte[0];
                if c == b'\n' {
                    return Some(String::from_utf8_lossy(&linha).trim().to_string());
                } else if c != b'\r' {
                    linha.push(c);
                }
            }
            Err(e) if e.kind() == ErrorKind::TimedOut || e.kind() == ErrorKind::WouldBlock => {
                if Instant::now() >= prazo && linha.is_empty() {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
}

fn escreve(porta: &mut dyn SerialPort, texto: &str) -> bool {
    porta.write_all(texto.as_bytes()).is_ok()
        && porta.write_all(b"\r\n").is_ok()
        && porta.flush().is_ok()
}

/// Handshake do lado dispositivo. Reenvia a SEED até o celular mandar AUTH.
fn handshake(porta: &mut dyn SerialPort, maquina: &mut Maquina, codigo: &str) -> bool {
    // 1. SEED (reenviada até receber AUTH)
    loop {
        let seed = maquina.seed_hex();
        if !escreve(porta, &format!("AT+BT_SEED={seed}")) {
            return false;
        }
        match ler_linha(porta, Instant::now() + Duration::from_millis(1500)) {
            Some(l) if l.starts_with("AT+BT_AUTH=") => {
                if !escreve(porta, "AT+BT_AUTH_OK") {
                    return false;
                }
                break;
            }
            Some(l) if !l.is_empty() => {
                println!("[{codigo}] ignorado durante SEED: {l}");
            }
            _ => { /* sem resposta; reenvia SEED */ }
        }
    }
    // 2. código de usuário
    loop {
        match ler_linha(porta, Instant::now() + Duration::from_secs(10)) {
            Some(l) if l.starts_with("AT+BT_COD_USER=") => {
                let v = l.trim_start_matches("AT+BT_COD_USER=");
                if !escreve(porta, &format!("AT+BT_COD_USER_OK={v}")) {
                    return false;
                }
                break;
            }
            Some(_) => {}
            None => return false,
        }
    }
    // 3. start dos frames
    loop {
        match ler_linha(porta, Instant::now() + Duration::from_secs(10)) {
            Some(l) if l == "AT_BT_PRM_START" => return true,
            Some(_) => {}
            None => return false,
        }
    }
}

fn main() {
    let cfg = config();
    if cfg.porta.is_empty() {
        eprintln!("uso: aparelho_serial --porta COM5 [--codigo CL-01] [--intervalo 1]");
        std::process::exit(2);
    }
    let tipo = Tipo::do_codigo(&cfg.codigo);
    println!(
        "Aparelho serial (BLUE TELEMATICS) · porta {} · {} ({}) · intervalo {}s",
        cfg.porta,
        cfg.codigo,
        tipo.rotulo(),
        cfg.intervalo_s
    );

    let mut porta = serialport::new(&cfg.porta, 115_200)
        .timeout(Duration::from_millis(500))
        .open()
        .unwrap_or_else(|e| {
            eprintln!("não consegui abrir {}: {e}", cfg.porta);
            eprintln!("confira a porta COM de ENTRADA do Bluetooth (SPP) no Windows.");
            std::process::exit(1);
        });

    let mut maquina = Maquina::nova(tipo);
    println!("aguardando o celular conectar por Bluetooth...");

    loop {
        if !handshake(porta.as_mut(), &mut maquina, &cfg.codigo) {
            // celular ainda não conectou ou caiu; tenta de novo
            thread::sleep(Duration::from_millis(500));
            continue;
        }
        println!("[{}] autenticado · disparando frames", cfg.codigo);
        loop {
            let linha = frame::encode(&maquina.proxima(cfg.intervalo_s as f64));
            if !escreve(porta.as_mut(), &linha) {
                println!("[{}] conexão caiu; aguardando reconexão", cfg.codigo);
                break;
            }
            thread::sleep(Duration::from_secs(cfg.intervalo_s.max(1)));
        }
    }
}
