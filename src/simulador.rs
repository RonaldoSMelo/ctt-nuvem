//! Simulação de uma máquina da frente: produz os SINAIS CRUS do rastreador
//! (não KPIs), acumulando horímetros, odômetro e combustível. É usada pelo
//! `aparelho` (TCP) e pelo `aparelho_serial` (porta COM Bluetooth), para que os
//! dois falem exatamente o mesmo frame.

use crate::sinais::{Sinais, Status2, Tipo};

/// Estado simulado de uma máquina.
pub struct Maquina {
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
    pub fn nova(tipo: Tipo) -> Self {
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

    /// Gerador pseudoaleatório simples (LCG). Exposto porque o aparelho usa para
    /// montar a seed do handshake.
    pub fn sorteio(&mut self) -> f64 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + self.sorteio() * (b - a)
    }

    /// Seed aleatória de 16 hex (para o `AT+BT_SEED=`).
    pub fn seed_hex(&mut self) -> String {
        let hi = (self.sorteio() * 4_294_967_295.0) as u32;
        let lo = (self.sorteio() * 4_294_967_295.0) as u32;
        format!("{hi:08X}{lo:08X}")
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

    /// Avança a simulação em `dt_s` segundos e devolve os sinais crus.
    pub fn proxima(&mut self, dt_s: f64) -> Sinais {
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

        let (vel, rpm, vazao, carga_motor) = match self.tipo {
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
                (vel, rpm, vazao, carga)
            }
            // ---- TRANSBORDO: desloca-se e às vezes fica ocioso com motor ligado ----
            Tipo::Transbordo => {
                self.fase += 1;
                if self.fase % 12 < 7 {
                    let vel = self.entre(8.0, 15.0);
                    (vel, self.entre(1100.0, 1500.0), self.entre(25.0, 40.0), self.entre(40.0, 65.0))
                } else {
                    // ocioso: motor ligado, parado (desperdício)
                    (0.0, self.entre(850.0, 1000.0), self.entre(8.0, 12.0), self.entre(10.0, 20.0))
                }
            }
            // ---- CAMINHÃO: viaja, enfrenta fila na usina, descarrega, volta ----
            Tipo::Caminhao => {
                self.fase += 1;
                let ciclo = self.fase % 40;
                if ciclo < 10 {
                    // viajando carregado
                    (self.entre(45.0, 65.0), self.entre(1300.0, 1600.0), self.entre(30.0, 45.0), self.entre(55.0, 80.0))
                } else if ciclo < 15 {
                    // fila na usina: parado, motor ligado
                    (0.0, self.entre(650.0, 780.0), self.entre(6.0, 10.0), self.entre(8.0, 18.0))
                } else if ciclo < 18 {
                    // descarregando
                    (0.0, self.entre(700.0, 900.0), self.entre(8.0, 14.0), self.entre(15.0, 30.0))
                } else if ciclo < 30 {
                    // voltando vazio
                    (self.entre(50.0, 70.0), self.entre(1200.0, 1500.0), self.entre(22.0, 32.0), self.entre(30.0, 50.0))
                } else {
                    // carregando no campo
                    (0.0, self.entre(650.0, 780.0), self.entre(6.0, 10.0), self.entre(8.0, 18.0))
                }
            }
        };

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
