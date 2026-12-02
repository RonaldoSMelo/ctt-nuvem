//! Codec do frame de tempo real do BLUE TELEMATICS (protocolo v01).
//!
//! `encode` monta a linha `AT+BT_PRM=<bytes HEX> <checksum>` a partir dos
//! `Sinais`; `decode` faz o caminho inverso, validando o checksum e aplicando
//! as escalas do manual (seção 3.4.1.1). A ordem e a largura dos campos seguem
//! o exemplo do manual. Onde o manual é ambíguo quanto à largura, mantemos
//! encode/decode simétricos — é o que importa para a simulação.
//!
//! NÃO implementa a autenticação `AT+BT_SEED`/`AT+BT_AUTH` (cálculo e chave de
//! empresa): isso é segredo do fabricante e está fora do escopo. Este módulo
//! cuida só do frame de DADOS.

use crate::sinais::{Sinais, Status2};

pub const PREFIXO: &str = "AT+BT_PRM=";
/// Bytes de dados (sem contar o checksum).
const N_DADOS: usize = 92;

// ---- escrita big-endian ----
struct Escritor {
    b: Vec<u8>,
}
impl Escritor {
    fn novo() -> Self {
        Escritor { b: Vec::with_capacity(N_DADOS) }
    }
    fn u8(&mut self, v: u8) {
        self.b.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.b.push((v >> 8) as u8);
        self.b.push(v as u8);
    }
    fn u32(&mut self, v: u32) {
        self.b.push((v >> 24) as u8);
        self.b.push((v >> 16) as u8);
        self.b.push((v >> 8) as u8);
        self.b.push(v as u8);
    }
    fn zeros(&mut self, n: usize) {
        for _ in 0..n {
            self.b.push(0);
        }
    }
}

fn u8_de(x: f64) -> u8 {
    x.round().clamp(0.0, 255.0) as u8
}
fn u16_de(x: f64) -> u16 {
    x.round().clamp(0.0, 65535.0) as u16
}
fn u32_de(x: f64) -> u32 {
    x.round().clamp(0.0, 4_294_967_295.0) as u32
}

/// Monta o frame `AT+BT_PRM=...` a partir dos sinais.
pub fn encode(s: &Sinais) -> String {
    let mut w = Escritor::novo();
    // 1-4 cabeçalho
    w.u8((s.ver_fw << 4) | (s.ver_proto & 0x0F));
    w.u8(0xFF); // reservado
    w.u8((s.pos_chave as u8) | ((s.motor as u8) << 1) | ((s.gps_valido as u8) << 2));
    w.u8(0x00); // reservado
    // 5-6 GPS lat/lon
    w.u32(((s.latitude * 1e7).round() as i64 + 0xFFFF_FFFFi64) as u32);
    w.u32(((s.longitude * 1e7).round() as i64 + 0xFFFF_FFFFi64) as u32);
    // 7-13 fix/hdop/sat/bussola/conexao/sinal/tensao
    w.u8(s.fix);
    w.u16(u16_de(s.hdop / 0.01));
    w.u8(s.satelites);
    w.u16(s.bussola_g);
    w.u8(s.conexao);
    w.u8(u8_de((-s.sinal_dbm) as f64));
    w.u16(u16_de(s.bateria_v / 0.05));
    // 14-16 horímetro motor / combustível total / odômetro
    w.u32(u32_de(s.horimetro_motor_h / 0.05));
    w.u32(u32_de(s.combustivel_total_l / 0.5));
    w.u32(u32_de(s.odometro_km / 0.125));
    // 17-18 velocidade / rpm
    w.u16(u16_de(s.velocidade_kmh / 0.1));
    w.u16(u16_de(s.rpm / 0.125));
    // 19-26 pedal/torque/carga motor/pressões
    w.u8(u8_de(s.pedal_pct / 0.4));
    w.u8(u8_de(s.torque_pct + 125.0));
    w.u8(u8_de(s.carga_motor_pct / 0.4));
    w.u8(u8_de(s.pressao_turbo_psi / 0.05));
    w.u8(u8_de(s.pressao_ar_adm_psi / 0.05));
    w.u8(u8_de(s.pressao_oleo_motor_kpa / 4.0));
    w.u8(u8_de(s.pressao_oleo_transm_kpa / 16.0));
    w.u8(u8_de(s.pressao_combustivel_kpa / 4.0));
    // 27-33 temperaturas
    w.u16(u16_de(s.temp_oleo_motor_c / 0.03125));
    w.u8(u8_de(s.temp_agua_c + 40.0));
    w.u8(u8_de(s.temp_ar_adm_c + 40.0));
    w.u8(u8_de(s.temp_ar_amb_c + 40.0));
    w.u16(u16_de((s.temp_oleo_transm_c + 273.0) / 0.03125));
    w.u8(u8_de(s.temp_fluido_hidr_c + 40.0));
    w.u8(u8_de(s.temp_combustivel_c + 40.0));
    // 34-37 vazão / níveis
    w.u16(u16_de(s.vazao_combustivel_lh / 0.05));
    w.u8(u8_de(s.nivel_combustivel_pct / 0.4));
    w.u8(u8_de(s.nivel_oleo_transm_pct / 0.4));
    w.u8(u8_de(s.nivel_fluido_hidr_pct / 0.4));
    // 38 status (falha/hélice/esteira/corte de base)
    w.u8(s.falha.para_u2()
        | (s.helice_radiador.para_u2() << 2)
        | (s.esteira_elevador.para_u2() << 4)
        | (s.corte_base.para_u2() << 6));
    // 39-40 altura implemento / vel unidade colheita
    w.u8(u8_de(s.altura_implemento_pct / 0.05));
    w.u8(u8_de(s.vel_unidade_colheita_rpm as f64));
    // 41 status (tomada força/piloto/indústria/descarga)
    w.u8(s.tomada_forca.para_u2()
        | (s.piloto_auto.para_u2() << 2)
        | (s.industria.para_u2() << 4)
        | (s.descarga_graos.para_u2() << 6));
    // 42-44 status22/23 + seções pulverização (não simulados)
    w.u8(0);
    w.u8(0);
    w.u16(0);
    // 45-46 horímetros elevador / piloto
    w.u32(u32_de(s.horimetro_elevador_h / 0.05));
    w.u32(u32_de(s.horimetro_piloto_h / 0.05));
    // 47-50 cana: pressões / altura corte / extrator
    w.u16(u16_de(s.pressao_corte_base_bar / 0.05));
    w.u16(u16_de(s.pressao_picador_bar / 0.05));
    w.u16(s.altura_corte_base);
    w.u16(u16_de(s.vel_extrator_rpm / 0.125));
    // 51 reservado
    w.zeros(8);

    debug_assert_eq!(w.b.len(), N_DADOS, "layout do frame fora de {N_DADOS} bytes");
    let chk = w.b.iter().fold(0u32, |a, &x| a + x as u32) as u8;
    w.b.push(chk);

    let mut hex = String::with_capacity(PREFIXO.len() + w.b.len() * 3);
    hex.push_str(PREFIXO);
    for (i, byte) in w.b.iter().enumerate() {
        if i > 0 {
            hex.push(' ');
        }
        hex.push_str(&format!("{byte:02X}"));
    }
    hex
}

// ---- leitura big-endian ----
struct Leitor<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Leitor<'a> {
    fn u8(&mut self) -> u8 {
        let v = self.b[self.i];
        self.i += 1;
        v
    }
    fn u16(&mut self) -> u16 {
        let v = ((self.b[self.i] as u16) << 8) | self.b[self.i + 1] as u16;
        self.i += 2;
        v
    }
    fn u32(&mut self) -> u32 {
        let mut v = 0u32;
        for _ in 0..4 {
            v = (v << 8) | self.b[self.i] as u32;
            self.i += 1;
        }
        v
    }
    fn pula(&mut self, n: usize) {
        self.i += n;
    }
}

/// Decodifica um frame `AT+BT_PRM=...`, validando o checksum.
pub fn decode(linha: &str) -> Result<Sinais, String> {
    let corpo = linha
        .trim()
        .strip_prefix(PREFIXO)
        .ok_or_else(|| "frame sem prefixo AT+BT_PRM=".to_string())?;
    let hex: String = corpo.chars().filter(|c| !c.is_whitespace()).collect();
    if hex.len() % 2 != 0 {
        return Err("frame com nibble solto".to_string());
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    let cs: Vec<char> = hex.chars().collect();
    for par in cs.chunks(2) {
        let s: String = par.iter().collect();
        let b = u8::from_str_radix(&s, 16).map_err(|_| format!("hex inválido: {s}"))?;
        bytes.push(b);
    }
    if bytes.len() != N_DADOS + 1 {
        return Err(format!("frame com {} bytes, esperados {}", bytes.len(), N_DADOS + 1));
    }
    let chk_esperado = bytes[..N_DADOS].iter().fold(0u32, |a, &x| a + x as u32) as u8;
    if chk_esperado != bytes[N_DADOS] {
        return Err("checksum não confere".to_string());
    }

    let mut r = Leitor { b: &bytes, i: 0 };
    let mut s = Sinais::default();
    let ver = r.u8();
    s.ver_fw = ver >> 4;
    s.ver_proto = ver & 0x0F;
    r.pula(1); // reservado
    let estado = r.u8();
    s.pos_chave = estado & 0b001 != 0;
    s.motor = estado & 0b010 != 0;
    s.gps_valido = estado & 0b100 != 0;
    r.pula(1); // reservado
    s.latitude = (r.u32() as f64 - 4_294_967_295.0) * 1e-7;
    s.longitude = (r.u32() as f64 - 4_294_967_295.0) * 1e-7;
    s.fix = r.u8();
    s.hdop = r.u16() as f64 * 0.01;
    s.satelites = r.u8();
    s.bussola_g = r.u16();
    s.conexao = r.u8();
    s.sinal_dbm = -(r.u8() as i32);
    s.bateria_v = r.u16() as f64 * 0.05;
    s.horimetro_motor_h = r.u32() as f64 * 0.05;
    s.combustivel_total_l = r.u32() as f64 * 0.5;
    s.odometro_km = r.u32() as f64 * 0.125;
    s.velocidade_kmh = r.u16() as f64 * 0.1;
    s.rpm = r.u16() as f64 * 0.125;
    s.pedal_pct = r.u8() as f64 * 0.4;
    s.torque_pct = r.u8() as f64 - 125.0;
    s.carga_motor_pct = r.u8() as f64 * 0.4;
    s.pressao_turbo_psi = r.u8() as f64 * 0.05;
    s.pressao_ar_adm_psi = r.u8() as f64 * 0.05;
    s.pressao_oleo_motor_kpa = r.u8() as f64 * 4.0;
    s.pressao_oleo_transm_kpa = r.u8() as f64 * 16.0;
    s.pressao_combustivel_kpa = r.u8() as f64 * 4.0;
    s.temp_oleo_motor_c = r.u16() as f64 * 0.03125;
    s.temp_agua_c = r.u8() as f64 - 40.0;
    s.temp_ar_adm_c = r.u8() as f64 - 40.0;
    s.temp_ar_amb_c = r.u8() as f64 - 40.0;
    s.temp_oleo_transm_c = r.u16() as f64 * 0.03125 - 273.0;
    s.temp_fluido_hidr_c = r.u8() as f64 - 40.0;
    s.temp_combustivel_c = r.u8() as f64 - 40.0;
    s.vazao_combustivel_lh = r.u16() as f64 * 0.05;
    s.nivel_combustivel_pct = r.u8() as f64 * 0.4;
    s.nivel_oleo_transm_pct = r.u8() as f64 * 0.4;
    s.nivel_fluido_hidr_pct = r.u8() as f64 * 0.4;
    let st18 = r.u8();
    s.falha = Status2::do_u2(st18 & 0b11);
    s.helice_radiador = Status2::do_u2((st18 >> 2) & 0b11);
    s.esteira_elevador = Status2::do_u2((st18 >> 4) & 0b11);
    s.corte_base = Status2::do_u2((st18 >> 6) & 0b11);
    s.altura_implemento_pct = r.u8() as f64 * 0.05;
    s.vel_unidade_colheita_rpm = r.u8() as u16;
    let st21 = r.u8();
    s.tomada_forca = Status2::do_u2(st21 & 0b11);
    s.piloto_auto = Status2::do_u2((st21 >> 2) & 0b11);
    s.industria = Status2::do_u2((st21 >> 4) & 0b11);
    s.descarga_graos = Status2::do_u2((st21 >> 6) & 0b11);
    r.pula(1 + 1 + 2); // status22 + status23 + seções pulverização
    s.horimetro_elevador_h = r.u32() as f64 * 0.05;
    s.horimetro_piloto_h = r.u32() as f64 * 0.05;
    s.pressao_corte_base_bar = r.u16() as f64 * 0.05;
    s.pressao_picador_bar = r.u16() as f64 * 0.05;
    s.altura_corte_base = r.u16();
    s.vel_extrator_rpm = r.u16() as f64 * 0.125;
    Ok(s)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::sinais::{Sinais, Status2};

    fn perto(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn conversoes_do_manual() {
        // Valores documentados no manual (seção 3.4.1.1).
        let mut s = Sinais::default();
        s.latitude = -23.1996573;
        s.longitude = -49.3769035;
        s.bussola_g = 348;
        s.bateria_v = 12.25; // 0x00F5 -> 245 * 0.05
        s.rpm = 750.0; // 0x1770 -> 6000 * 0.125
        let d = decode(&encode(&s)).unwrap();
        assert!(perto(d.latitude, -23.1996573, 1e-6), "lat {}", d.latitude);
        assert!(perto(d.longitude, -49.3769035, 1e-6), "lon {}", d.longitude);
        assert_eq!(d.bussola_g, 348);
        assert!(perto(d.bateria_v, 12.25, 1e-9), "bat {}", d.bateria_v);
        assert!(perto(d.rpm, 750.0, 1e-9), "rpm {}", d.rpm);
    }

    #[test]
    fn ida_e_volta_estavel() {
        let mut s = Sinais::default();
        s.pos_chave = true;
        s.motor = true;
        s.latitude = -20.5362606;
        s.longitude = -50.5546798;
        s.velocidade_kmh = 5.4;
        s.rpm = 2010.0;
        s.temp_agua_c = 86.0;
        s.vazao_combustivel_lh = 42.5;
        s.nivel_combustivel_pct = 71.2;
        s.odometro_km = 48230.0;
        s.horimetro_motor_h = 12010.3;
        s.corte_base = Status2::Ligado;
        s.piloto_auto = Status2::Ligado;
        s.pressao_corte_base_bar = 255.0;
        s.pressao_picador_bar = 180.0;
        s.vel_extrator_rpm = 980.0;
        s.altura_implemento_pct = 12.0;
        let f1 = encode(&s);
        let d = decode(&f1).unwrap();
        let f2 = encode(&d); // encode(decode(encode(x))) deve ser idêntico
        assert_eq!(f1, f2, "frame não é estável no round-trip");
        assert!(d.motor && d.pos_chave);
        assert!(d.corte_base.ligado() && d.piloto_auto.ligado());
        assert!(perto(d.velocidade_kmh, 5.4, 0.05));
        assert!(perto(d.rpm, 2010.0, 0.2));
        assert!(perto(d.vazao_combustivel_lh, 42.5, 0.05));
    }

    #[test]
    fn checksum_errado_e_rejeitado() {
        let s = Sinais::default();
        let bom = encode(&s);
        // corrompe o último byte (checksum).
        let mut ruim = bom.clone();
        let ult = ruim.pop().unwrap();
        ruim.push(if ult == '0' { '1' } else { '0' });
        assert!(decode(&ruim).is_err());
    }
}
