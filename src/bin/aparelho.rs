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
use ctt_nuvem::sinais::{Sinais, Status2, Tipo};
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

/// Estado simulado de uma máquina: acumula horímetros/odômetro/combustível e,
/// a cada passo, devolve os SINAIS CRUS (não KPIs) do rastreador.
struct Maquina {
    tipo: Tipo,
    lat: f64,
    lon: f64,
    rng: u64,
    fase: u32,
    sentido: bool,
    horimetro_motor: f64,
    horimetro_elevador: f64,
    horimetro_piloto: f64,
    combustivel_total: f64,
    odometro: f64,
    nivel_combustivel: f64,
    parada_restante: i32,
}

impl Maquina {
    fn nova(tipo: Tipo) -> Self {
        let (lat, lon, nivel, odom) = match tipo {
            Tipo::Colhedora => (-20.5362606, -50.5546798, 72.0, 15320.0),
            Tipo::Transbordo => (-20.5361500, -50.5545000, 85.0, 30110.0),
            Tipo::Caminhao => (-20.5360000, -50.5550000, 60.0, 148230.0),
        };
        Maquina {
            tipo,
            lat,
            lon,
            rng: 0x1234_5678_9abc_def0 ^ (odom as u64),
            fase: 0,
            sentido: true,
            horimetro_motor: 12010.3,
            horimetro_elevador: 9880.5,
            horimetro_piloto: 7540.2,
            combustivel_total: 48210.0,
            odometro: odom,
            nivel_combustivel: nivel,
            parada_restante: 0,
        }
    }

    fn sorteio(&mut self) -> f64 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + self.sorteio() * (b - a)
    }

    /// Sinais comuns de quando o motor está desligado (parada/abastecimento).
    fn parado(&mut self) -> Sinais {
        let mut s = Sinais::default();
        s.pos_chave = false;
        s.motor = false;
        s.gps_valido = true;
        s.latitude = self.lat;
        s.longitude = self.lon;
        s.bussola_g = (self.sorteio() * 359.0) as u16;
        s.sinal_dbm = -(70 + (self.sorteio() * 15.0) as i32);
        s.bateria_v = self.entre(12.4, 12.7);
        s.horimetro_motor_h = self.horimetro_motor;
        s.horimetro_elevador_h = self.horimetro_elevador;
        s.horimetro_piloto_h = self.horimetro_piloto;
        s.combustivel_total_l = self.combustivel_total;
        s.odometro_km = self.odometro;
        s.nivel_combustivel_pct = self.nivel_combustivel;
        s.nivel_fluido_hidr_pct = 70.0;
        s.temp_agua_c = 60.0;
        s.temp_oleo_motor_c = 62.0;
        s
    }

    fn proxima(&mut self, dt_s: f64) -> Sinais {
        // Parada eventual (abastecimento, troca de turno): motor desligado.
        if self.parada_restante == 0 && self.sorteio() < 0.02 {
            self.parada_restante = 5 + (self.sorteio() * 6.0) as i32;
        }
        if self.parada_restante > 0 {
            self.parada_restante -= 1;
            return self.parado();
        }

        let mut s = Sinais::default();
        s.pos_chave = true;
        s.motor = true;
        s.gps_valido = true;

        let (vel, rpm, vazao, carga_motor, cana) = match self.tipo {
            // ---- COLHEDORA DE CANA: alterna COLHENDO e MANOBRA (cabeceira) ----
            Tipo::Colhedora => {
                self.fase += 1;
                let colhendo = (self.fase % 18) < 15;
                let vel = if colhendo { self.entre(4.5, 6.5) } else { self.entre(2.0, 3.5) };
                let rpm = if colhendo { self.entre(1950.0, 2100.0) } else { self.entre(1500.0, 1750.0) };
                let vazao = if colhendo { self.entre(45.0, 62.0) } else { self.entre(22.0, 30.0) };
                let carga = if colhendo { self.entre(70.0, 92.0) } else { self.entre(35.0, 55.0) };
                if colhendo {
                    self.horimetro_elevador += dt_s / 3600.0;
                    self.horimetro_piloto += dt_s / 3600.0;
                    s.corte_base = Status2::Ligado;
                    s.piloto_auto = Status2::Ligado;
                    s.esteira_elevador = Status2::Ligado;
                } else {
                    s.corte_base = Status2::Desligado;
                    s.piloto_auto = Status2::Desligado;
                    s.esteira_elevador = Status2::Desligado;
                }
                s.pressao_corte_base_bar = if colhendo { self.entre(180.0, 255.0) } else { self.entre(20.0, 60.0) };
                s.pressao_picador_bar = if colhendo { self.entre(150.0, 210.0) } else { self.entre(15.0, 40.0) };
                s.vel_extrator_rpm = if colhendo { self.entre(850.0, 1050.0) } else { self.entre(300.0, 500.0) };
                s.vel_unidade_colheita_rpm = if colhendo { 180 + (self.sorteio() * 50.0) as u16 } else { 0 };
                s.altura_implemento_pct = if colhendo { self.entre(8.0, 35.0) } else { self.entre(40.0, 70.0) };
                (vel, rpm, vazao, carga, true)
            }
            // ---- TRANSBORDO: desloca-se e às vezes fica ocioso com motor ligado ----
            Tipo::Transbordo => {
                self.fase += 1;
                if self.fase % 12 < 7 {
                    let vel = self.entre(8.0, 15.0);
                    (vel, self.entre(1100.0, 1500.0), self.entre(25.0, 40.0), self.entre(40.0, 65.0), false)
                } else {
                    // ocioso: motor ligado, parado (desperdício)
                    (0.0, self.entre(850.0, 1000.0), self.entre(8.0, 12.0), self.entre(10.0, 20.0), false)
                }
            }
            // ---- CAMINHÃO: viaja, enfrenta fila na usina, descarrega, volta ----
            Tipo::Caminhao => {
                self.fase += 1;
                let ciclo = self.fase % 40;
                if ciclo < 10 {
                    // viajando carregado
                    (self.entre(45.0, 65.0), self.entre(1300.0, 1600.0), self.entre(30.0, 45.0), self.entre(55.0, 80.0), false)
                } else if ciclo < 15 {
                    // fila na usina: parado, motor ligado
                    (0.0, self.entre(650.0, 780.0), self.entre(6.0, 10.0), self.entre(8.0, 18.0), false)
                } else if ciclo < 18 {
                    // descarregando
                    (0.0, self.entre(700.0, 900.0), self.entre(8.0, 14.0), self.entre(15.0, 30.0), false)
                } else if ciclo < 30 {
                    // voltando vazio
                    (self.entre(50.0, 70.0), self.entre(1200.0, 1500.0), self.entre(22.0, 32.0), self.entre(30.0, 50.0), false)
                } else {
                    // carregando no campo
                    (0.0, self.entre(650.0, 780.0), self.entre(6.0, 10.0), self.entre(8.0, 18.0), false)
                }
            }
        };
        let _ = cana;

        // acumuladores (motor ligado)
        self.horimetro_motor += dt_s / 3600.0;
        self.combustivel_total += vazao * dt_s / 3600.0;
        self.odometro += vel * dt_s / 3600.0;
        self.nivel_combustivel = (self.nivel_combustivel - vazao * 0.0008).clamp(0.0, 100.0);

        // GPS: anda quando em movimento, senão vibra parado
        if vel > 0.3 {
            let dir = if self.sentido { 1.0 } else { -1.0 };
            let passo = vel * 0.0000008 * dir;
            self.lat += passo;
            self.lon += passo * 0.5;
            if self.sorteio() < 0.05 {
                self.sentido = !self.sentido;
            }
        } else {
            self.lat += (self.sorteio() - 0.5) * 0.000003;
            self.lon += (self.sorteio() - 0.5) * 0.000003;
        }

        s.latitude = self.lat;
        s.longitude = self.lon;
        s.fix = 3;
        s.hdop = self.entre(0.6, 1.2);
        s.satelites = 9 + (self.sorteio() * 4.0) as u8;
        s.bussola_g = (self.sorteio() * 359.0) as u16;
        s.conexao = 1; // LTE
        s.sinal_dbm = -(68 + (self.sorteio() * 17.0) as i32);
        s.bateria_v = self.entre(13.1, 13.7);
        s.horimetro_motor_h = self.horimetro_motor;
        s.horimetro_elevador_h = self.horimetro_elevador;
        s.horimetro_piloto_h = self.horimetro_piloto;
        s.combustivel_total_l = self.combustivel_total;
        s.odometro_km = self.odometro;
        s.velocidade_kmh = vel;
        s.rpm = rpm;
        s.pedal_pct = (carga_motor * 0.9).clamp(0.0, 100.0);
        s.torque_pct = carga_motor.clamp(0.0, 125.0);
        s.carga_motor_pct = carga_motor;
        s.pressao_turbo_psi = self.entre(8.0, 22.0);
        s.pressao_oleo_motor_kpa = self.entre(320.0, 480.0);
        s.pressao_combustivel_kpa = self.entre(350.0, 560.0);
        s.temp_agua_c = self.entre(82.0, 94.0);
        s.temp_oleo_motor_c = self.entre(90.0, 108.0);
        s.temp_fluido_hidr_c = self.entre(55.0, 78.0);
        s.vazao_combustivel_lh = vazao;
        s.nivel_combustivel_pct = self.nivel_combustivel;
        s.nivel_fluido_hidr_pct = self.entre(60.0, 80.0);
        s
    }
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
        let hi = (m.sorteio() * 4_294_967_295.0) as u32;
        let lo = (m.sorteio() * 4_294_967_295.0) as u32;
        format!("{hi:08X}{lo:08X}")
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
