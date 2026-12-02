//! Sinais decodificados de um frame de telemetria.
//!
//! São os dados CRUS que o rastreador entrega (CAN/J1939 + GPS + horímetros),
//! já convertidos para unidades de engenharia. NÃO há aqui nenhum KPI de
//! negócio (produtividade t/h, perda, peso, carga): o aparelho não mede isso —
//! esses indicadores são derivados depois, no Oracle/APEX, a partir destes
//! sinais. Os campos de cana (corte de base, picador, extrator, elevador,
//! piloto...) só vêm preenchidos numa colhedora.

use serde_json::{json, Value};

/// Tipo de equipamento, derivado do prefixo do código (CL/TB/CA).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Colhedora,
    Transbordo,
    Caminhao,
}

impl Tipo {
    pub fn do_codigo(codigo: &str) -> Tipo {
        match codigo.get(0..2) {
            Some("CL") => Tipo::Colhedora,
            Some("TB") => Tipo::Transbordo,
            _ => Tipo::Caminhao,
        }
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Tipo::Colhedora => "colhedora",
            Tipo::Transbordo => "transbordo",
            Tipo::Caminhao => "caminhao",
        }
    }
}

/// Status de 2 bits usado em vários campos do frame (0..3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status2 {
    Desligado,
    Ligado,
    Erro,
    NaoAvaliado,
}

impl Status2 {
    pub fn do_u2(v: u8) -> Status2 {
        match v & 0b11 {
            0 => Status2::Desligado,
            1 => Status2::Ligado,
            2 => Status2::Erro,
            _ => Status2::NaoAvaliado,
        }
    }

    pub fn para_u2(self) -> u8 {
        match self {
            Status2::Desligado => 0,
            Status2::Ligado => 1,
            Status2::Erro => 2,
            Status2::NaoAvaliado => 3,
        }
    }

    pub fn texto(self) -> &'static str {
        match self {
            Status2::Desligado => "DESLIGADO",
            Status2::Ligado => "LIGADO",
            Status2::Erro => "ERRO",
            Status2::NaoAvaliado => "NAO_AVALIADO",
        }
    }

    pub fn ligado(self) -> bool {
        self == Status2::Ligado
    }
}

/// Todos os sinais crus de uma leitura.
#[derive(Clone, Debug)]
pub struct Sinais {
    pub ver_fw: u8,
    pub ver_proto: u8,
    // estado (bitmask do byte 07)
    pub pos_chave: bool,
    pub motor: bool,
    pub gps_valido: bool,
    // GPS
    pub latitude: f64,
    pub longitude: f64,
    pub fix: u8,
    pub hdop: f64,
    pub satelites: u8,
    pub bussola_g: u16,
    // conexão / sinal / bateria
    pub conexao: u8, // 0 NA, 1 LTE, 2 WIFI
    pub sinal_dbm: i32,
    pub bateria_v: f64,
    // motor / deslocamento
    pub horimetro_motor_h: f64,
    pub combustivel_total_l: f64,
    pub odometro_km: f64,
    pub velocidade_kmh: f64,
    pub rpm: f64,
    pub pedal_pct: f64,
    pub torque_pct: f64,
    pub carga_motor_pct: f64,
    // pressões
    pub pressao_turbo_psi: f64,
    pub pressao_ar_adm_psi: f64,
    pub pressao_oleo_motor_kpa: f64,
    pub pressao_oleo_transm_kpa: f64,
    pub pressao_combustivel_kpa: f64,
    // temperaturas
    pub temp_oleo_motor_c: f64,
    pub temp_agua_c: f64,
    pub temp_ar_adm_c: f64,
    pub temp_ar_amb_c: f64,
    pub temp_oleo_transm_c: f64,
    pub temp_fluido_hidr_c: f64,
    pub temp_combustivel_c: f64,
    // fluidos
    pub vazao_combustivel_lh: f64,
    pub nivel_combustivel_pct: f64,
    pub nivel_oleo_transm_pct: f64,
    pub nivel_fluido_hidr_pct: f64,
    // status byte 18
    pub falha: Status2,
    pub helice_radiador: Status2,
    pub esteira_elevador: Status2,
    pub corte_base: Status2,
    // implemento / colheita
    pub altura_implemento_pct: f64,
    pub vel_unidade_colheita_rpm: u16,
    // status byte 21
    pub tomada_forca: Status2,
    pub piloto_auto: Status2,
    pub industria: Status2,
    pub descarga_graos: Status2,
    // horímetros extras
    pub horimetro_elevador_h: f64,
    pub horimetro_piloto_h: f64,
    // cana
    pub pressao_corte_base_bar: f64,
    pub pressao_picador_bar: f64,
    pub altura_corte_base: u16,
    pub vel_extrator_rpm: f64,
}

impl Default for Sinais {
    fn default() -> Self {
        Sinais {
            ver_fw: 1,
            ver_proto: 2,
            pos_chave: false,
            motor: false,
            gps_valido: true,
            latitude: 0.0,
            longitude: 0.0,
            fix: 3,
            hdop: 0.8,
            satelites: 11,
            bussola_g: 0,
            conexao: 1,
            sinal_dbm: -75,
            bateria_v: 13.2,
            horimetro_motor_h: 0.0,
            combustivel_total_l: 0.0,
            odometro_km: 0.0,
            velocidade_kmh: 0.0,
            rpm: 0.0,
            pedal_pct: 0.0,
            torque_pct: 0.0,
            carga_motor_pct: 0.0,
            pressao_turbo_psi: 0.0,
            pressao_ar_adm_psi: 0.0,
            pressao_oleo_motor_kpa: 0.0,
            pressao_oleo_transm_kpa: 0.0,
            pressao_combustivel_kpa: 0.0,
            temp_oleo_motor_c: 0.0,
            temp_agua_c: 0.0,
            temp_ar_adm_c: 0.0,
            temp_ar_amb_c: 0.0,
            temp_oleo_transm_c: 0.0,
            temp_fluido_hidr_c: 0.0,
            temp_combustivel_c: 0.0,
            vazao_combustivel_lh: 0.0,
            nivel_combustivel_pct: 0.0,
            nivel_oleo_transm_pct: 0.0,
            nivel_fluido_hidr_pct: 0.0,
            falha: Status2::Desligado,
            helice_radiador: Status2::Desligado,
            esteira_elevador: Status2::Desligado,
            corte_base: Status2::Desligado,
            altura_implemento_pct: 0.0,
            vel_unidade_colheita_rpm: 0,
            tomada_forca: Status2::Desligado,
            piloto_auto: Status2::Desligado,
            industria: Status2::Desligado,
            descarga_graos: Status2::Desligado,
            horimetro_elevador_h: 0.0,
            horimetro_piloto_h: 0.0,
            pressao_corte_base_bar: 0.0,
            pressao_picador_bar: 0.0,
            altura_corte_base: 0,
            vel_extrator_rpm: 0.0,
        }
    }
}

impl Sinais {
    /// Regra de negócio do projeto: só está "em operação" com o motor ligado.
    pub fn em_operacao(&self) -> bool {
        self.motor
    }

    /// Rótulo de estado DERIVADO dos sinais crus (o frame não tem "estado").
    /// É uma leitura humana da situação, a partir do que o aparelho mede.
    pub fn estado(&self, tipo: Tipo) -> &'static str {
        if !self.motor {
            return "PARADO";
        }
        let andando = self.velocidade_kmh > 1.0;
        match tipo {
            Tipo::Colhedora => {
                if self.corte_base.ligado() && self.velocidade_kmh > 0.3 {
                    "COLHENDO"
                } else {
                    "MANOBRA"
                }
            }
            Tipo::Transbordo => {
                if andando {
                    "DESLOCANDO"
                } else {
                    "OCIOSO"
                }
            }
            Tipo::Caminhao => {
                if andando {
                    "VIAJANDO"
                } else {
                    "PARADO_MOTOR_LIGADO"
                }
            }
        }
    }

    /// Monta o `carga` JSON (sinais crus + rótulos derivados) que vai ao Oracle.
    /// Os campos de cana só saem preenchidos de verdade na colhedora; nos demais
    /// o aparelho os mantém zerados/DESLIGADO (como no equipamento real).
    pub fn to_carga(&self, tipo: Tipo) -> Value {
        let r1 = |v: f64| (v * 10.0).round() / 10.0;
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        json!({
            // rótulos derivados (para o painel)
            "estado": self.estado(tipo),
            "em_operacao": self.em_operacao(),
            // estado elétrico
            "motor": if self.motor { "LIGADO" } else { "DESLIGADO" },
            "pos_chave": if self.pos_chave { "LIGADA" } else { "DESLIGADA" },
            // GPS
            "gps_valido": self.gps_valido,
            "latitude": (self.latitude * 1e7).round() / 1e7,
            "longitude": (self.longitude * 1e7).round() / 1e7,
            "fix": self.fix,
            "hdop": r2(self.hdop),
            "satelites": self.satelites,
            "bussola_g": self.bussola_g,
            // conexão
            "conexao": match self.conexao { 1 => "LTE", 2 => "WIFI", _ => "NA" },
            "sinal_dbm": self.sinal_dbm,
            "bateria_v": r2(self.bateria_v),
            // motor / deslocamento
            "horimetro_motor_h": r2(self.horimetro_motor_h),
            "combustivel_total_l": r1(self.combustivel_total_l),
            "odometro_km": r1(self.odometro_km),
            "velocidade_kmh": r1(self.velocidade_kmh),
            "rpm": self.rpm.round() as i64,
            "pedal_pct": r1(self.pedal_pct),
            "torque_pct": r1(self.torque_pct),
            "carga_motor_pct": r1(self.carga_motor_pct),
            // pressões
            "pressao_turbo_psi": r1(self.pressao_turbo_psi),
            "pressao_oleo_motor_kpa": r1(self.pressao_oleo_motor_kpa),
            "pressao_combustivel_kpa": r1(self.pressao_combustivel_kpa),
            // temperaturas
            "temp_agua_c": r1(self.temp_agua_c),
            "temp_oleo_motor_c": r1(self.temp_oleo_motor_c),
            "temp_fluido_hidr_c": r1(self.temp_fluido_hidr_c),
            // fluidos
            "vazao_combustivel_lh": r1(self.vazao_combustivel_lh),
            "nivel_combustivel_pct": r1(self.nivel_combustivel_pct),
            "nivel_fluido_hidr_pct": r1(self.nivel_fluido_hidr_pct),
            // cana (preenchido só na colhedora)
            "corte_base": self.corte_base.texto(),
            "altura_implemento_pct": r1(self.altura_implemento_pct),
            "vel_unidade_colheita_rpm": self.vel_unidade_colheita_rpm,
            "piloto_auto": self.piloto_auto.texto(),
            "pressao_corte_base_bar": r2(self.pressao_corte_base_bar),
            "pressao_picador_bar": r2(self.pressao_picador_bar),
            "vel_extrator_rpm": self.vel_extrator_rpm.round() as i64,
            "horimetro_elevador_h": r2(self.horimetro_elevador_h),
            "horimetro_piloto_h": r2(self.horimetro_piloto_h),
        })
    }
}
