// Porta Dart do codec do frame BLUE TELEMATICS (protocolo v01), espelhando o
// modulo Rust `ctt_nuvem::frame`/`sinais`. Mantem encode/decode simetricos e as
// mesmas escalas do manual (secao 3.4.1.1), para o tablet web exercitar o frame
// real (monta em HEX e decodifica de volta) e emitir os SINAIS CRUS.
//
// Nao ha autenticacao (AT+BT_SEED/AT+BT_AUTH): segredo do fabricante, fora de
// escopo. So o frame de DADOS.

const String prefixo = 'AT+BT_PRM=';
const int nDados = 92; // bytes de dados, sem o checksum

enum Tipo { colhedora, transbordo, caminhao }

Tipo tipoDoCodigo(String codigo) {
  final p = codigo.length >= 2 ? codigo.substring(0, 2) : '';
  if (p == 'CL') return Tipo.colhedora;
  if (p == 'TB') return Tipo.transbordo;
  return Tipo.caminhao;
}

String rotuloTipo(Tipo t) => switch (t) {
      Tipo.colhedora => 'colhedora',
      Tipo.transbordo => 'transbordo',
      Tipo.caminhao => 'caminhao',
    };

enum Status2 { desligado, ligado, erro, naoAvaliado }

int status2ParaU2(Status2 s) => switch (s) {
      Status2.desligado => 0,
      Status2.ligado => 1,
      Status2.erro => 2,
      Status2.naoAvaliado => 3,
    };

Status2 status2DeU2(int v) => switch (v & 0x3) {
      0 => Status2.desligado,
      1 => Status2.ligado,
      2 => Status2.erro,
      _ => Status2.naoAvaliado,
    };

String status2Texto(Status2 s) => switch (s) {
      Status2.desligado => 'DESLIGADO',
      Status2.ligado => 'LIGADO',
      Status2.erro => 'ERRO',
      Status2.naoAvaliado => 'NAO_AVALIADO',
    };

/// Sinais crus de uma leitura (unidades de engenharia).
class Sinais {
  int verFw = 1;
  int verProto = 2;
  bool posChave = false;
  bool motor = false;
  bool gpsValido = true;
  double latitude = 0;
  double longitude = 0;
  int fix = 3;
  double hdop = 0.8;
  int satelites = 11;
  int bussolaG = 0;
  int conexao = 1; // 0 NA, 1 LTE, 2 WIFI
  int sinalDbm = -75;
  double bateriaV = 13.2;
  double horimetroMotorH = 0;
  double combustivelTotalL = 0;
  double odometroKm = 0;
  double velocidadeKmh = 0;
  double rpm = 0;
  double pedalPct = 0;
  double torquePct = 0;
  double cargaMotorPct = 0;
  double pressaoTurboPsi = 0;
  double pressaoArAdmPsi = 0;
  double pressaoOleoMotorKpa = 0;
  double pressaoOleoTransmKpa = 0;
  double pressaoCombustivelKpa = 0;
  double tempOleoMotorC = 0;
  double tempAguaC = 0;
  double tempArAdmC = 0;
  double tempArAmbC = 0;
  double tempOleoTransmC = 0;
  double tempFluidoHidrC = 0;
  double tempCombustivelC = 0;
  double vazaoCombustivelLh = 0;
  double nivelCombustivelPct = 0;
  double nivelOleoTransmPct = 0;
  double nivelFluidoHidrPct = 0;
  Status2 falha = Status2.desligado;
  Status2 heliceRadiador = Status2.desligado;
  Status2 esteiraElevador = Status2.desligado;
  Status2 corteBase = Status2.desligado;
  double alturaImplementoPct = 0;
  int velUnidadeColheitaRpm = 0;
  Status2 tomadaForca = Status2.desligado;
  Status2 pilotoAuto = Status2.desligado;
  Status2 industria = Status2.desligado;
  Status2 descargaGraos = Status2.desligado;
  double horimetroElevadorH = 0;
  double horimetroPilotoH = 0;
  double pressaoCorteBaseBar = 0;
  double pressaoPicadorBar = 0;
  int alturaCorteBase = 0;
  double velExtratorRpm = 0;

  bool get emOperacao => motor;

  String estado(Tipo tipo) {
    if (!motor) return 'PARADO';
    final andando = velocidadeKmh > 1.0;
    switch (tipo) {
      case Tipo.colhedora:
        return (corteBase == Status2.ligado && velocidadeKmh > 0.3)
            ? 'COLHENDO'
            : 'MANOBRA';
      case Tipo.transbordo:
        return andando ? 'DESLOCANDO' : 'OCIOSO';
      case Tipo.caminhao:
        return andando ? 'VIAJANDO' : 'PARADO_MOTOR_LIGADO';
    }
  }

  double _r1(double v) => (v * 10).round() / 10;
  double _r2(double v) => (v * 100).round() / 100;

  /// Monta o `carga` JSON (mesmas chaves do lado Rust).
  Map<String, dynamic> toCarga(Tipo tipo) => {
        'estado': estado(tipo),
        'em_operacao': emOperacao,
        'motor': motor ? 'LIGADO' : 'DESLIGADO',
        'pos_chave': posChave ? 'LIGADA' : 'DESLIGADA',
        'gps_valido': gpsValido,
        'latitude': (latitude * 1e7).round() / 1e7,
        'longitude': (longitude * 1e7).round() / 1e7,
        'fix': fix,
        'hdop': _r2(hdop),
        'satelites': satelites,
        'bussola_g': bussolaG,
        'conexao': conexao == 1 ? 'LTE' : (conexao == 2 ? 'WIFI' : 'NA'),
        'sinal_dbm': sinalDbm,
        'bateria_v': _r2(bateriaV),
        'horimetro_motor_h': _r2(horimetroMotorH),
        'combustivel_total_l': _r1(combustivelTotalL),
        'odometro_km': _r1(odometroKm),
        'velocidade_kmh': _r1(velocidadeKmh),
        'rpm': rpm.round(),
        'pedal_pct': _r1(pedalPct),
        'torque_pct': _r1(torquePct),
        'carga_motor_pct': _r1(cargaMotorPct),
        'pressao_turbo_psi': _r1(pressaoTurboPsi),
        'pressao_oleo_motor_kpa': _r1(pressaoOleoMotorKpa),
        'pressao_combustivel_kpa': _r1(pressaoCombustivelKpa),
        'temp_agua_c': _r1(tempAguaC),
        'temp_oleo_motor_c': _r1(tempOleoMotorC),
        'temp_fluido_hidr_c': _r1(tempFluidoHidrC),
        'vazao_combustivel_lh': _r1(vazaoCombustivelLh),
        'nivel_combustivel_pct': _r1(nivelCombustivelPct),
        'nivel_fluido_hidr_pct': _r1(nivelFluidoHidrPct),
        'corte_base': status2Texto(corteBase),
        'altura_implemento_pct': _r1(alturaImplementoPct),
        'vel_unidade_colheita_rpm': velUnidadeColheitaRpm,
        'piloto_auto': status2Texto(pilotoAuto),
        'pressao_corte_base_bar': _r2(pressaoCorteBaseBar),
        'pressao_picador_bar': _r2(pressaoPicadorBar),
        'vel_extrator_rpm': velExtratorRpm.round(),
        'horimetro_elevador_h': _r2(horimetroElevadorH),
        'horimetro_piloto_h': _r2(horimetroPilotoH),
      };
}

// ---- escrita big-endian ----
int _u8(double x) => x.round().clamp(0, 255);
int _u16(double x) => x.round().clamp(0, 65535);
int _u32(double x) => x.round().clamp(0, 4294967295);

void _pU8(List<int> b, int v) => b.add(v & 0xFF);
void _pU16(List<int> b, int v) {
  b.add((v >> 8) & 0xFF);
  b.add(v & 0xFF);
}

void _pU32(List<int> b, int v) {
  b.add((v >> 24) & 0xFF);
  b.add((v >> 16) & 0xFF);
  b.add((v >> 8) & 0xFF);
  b.add(v & 0xFF);
}

String codificar(Sinais s) {
  final b = <int>[];
  _pU8(b, ((s.verFw << 4) | (s.verProto & 0x0F)) & 0xFF);
  _pU8(b, 0xFF);
  _pU8(b, (s.posChave ? 1 : 0) | (s.motor ? 2 : 0) | (s.gpsValido ? 4 : 0));
  _pU8(b, 0x00);
  _pU32(b, ((s.latitude * 1e7).round() + 0xFFFFFFFF) & 0xFFFFFFFF);
  _pU32(b, ((s.longitude * 1e7).round() + 0xFFFFFFFF) & 0xFFFFFFFF);
  _pU8(b, s.fix & 0xFF);
  _pU16(b, _u16(s.hdop / 0.01));
  _pU8(b, s.satelites & 0xFF);
  _pU16(b, s.bussolaG & 0xFFFF);
  _pU8(b, s.conexao & 0xFF);
  _pU8(b, _u8((-s.sinalDbm).toDouble()));
  _pU16(b, _u16(s.bateriaV / 0.05));
  _pU32(b, _u32(s.horimetroMotorH / 0.05));
  _pU32(b, _u32(s.combustivelTotalL / 0.5));
  _pU32(b, _u32(s.odometroKm / 0.125));
  _pU16(b, _u16(s.velocidadeKmh / 0.1));
  _pU16(b, _u16(s.rpm / 0.125));
  _pU8(b, _u8(s.pedalPct / 0.4));
  _pU8(b, _u8(s.torquePct + 125.0));
  _pU8(b, _u8(s.cargaMotorPct / 0.4));
  _pU8(b, _u8(s.pressaoTurboPsi / 0.05));
  _pU8(b, _u8(s.pressaoArAdmPsi / 0.05));
  _pU8(b, _u8(s.pressaoOleoMotorKpa / 4.0));
  _pU8(b, _u8(s.pressaoOleoTransmKpa / 16.0));
  _pU8(b, _u8(s.pressaoCombustivelKpa / 4.0));
  _pU16(b, _u16(s.tempOleoMotorC / 0.03125));
  _pU8(b, _u8(s.tempAguaC + 40.0));
  _pU8(b, _u8(s.tempArAdmC + 40.0));
  _pU8(b, _u8(s.tempArAmbC + 40.0));
  _pU16(b, _u16((s.tempOleoTransmC + 273.0) / 0.03125));
  _pU8(b, _u8(s.tempFluidoHidrC + 40.0));
  _pU8(b, _u8(s.tempCombustivelC + 40.0));
  _pU16(b, _u16(s.vazaoCombustivelLh / 0.05));
  _pU8(b, _u8(s.nivelCombustivelPct / 0.4));
  _pU8(b, _u8(s.nivelOleoTransmPct / 0.4));
  _pU8(b, _u8(s.nivelFluidoHidrPct / 0.4));
  _pU8(
      b,
      status2ParaU2(s.falha) |
          (status2ParaU2(s.heliceRadiador) << 2) |
          (status2ParaU2(s.esteiraElevador) << 4) |
          (status2ParaU2(s.corteBase) << 6));
  _pU8(b, _u8(s.alturaImplementoPct / 0.05));
  _pU8(b, _u8(s.velUnidadeColheitaRpm.toDouble()));
  _pU8(
      b,
      status2ParaU2(s.tomadaForca) |
          (status2ParaU2(s.pilotoAuto) << 2) |
          (status2ParaU2(s.industria) << 4) |
          (status2ParaU2(s.descargaGraos) << 6));
  _pU8(b, 0);
  _pU8(b, 0);
  _pU16(b, 0);
  _pU32(b, _u32(s.horimetroElevadorH / 0.05));
  _pU32(b, _u32(s.horimetroPilotoH / 0.05));
  _pU16(b, _u16(s.pressaoCorteBaseBar / 0.05));
  _pU16(b, _u16(s.pressaoPicadorBar / 0.05));
  _pU16(b, s.alturaCorteBase & 0xFFFF);
  _pU16(b, _u16(s.velExtratorRpm / 0.125));
  for (var i = 0; i < 8; i++) {
    b.add(0);
  }
  assert(b.length == nDados);
  var chk = 0;
  for (final x in b) {
    chk += x;
  }
  b.add(chk & 0xFF);

  final sb = StringBuffer(prefixo);
  for (var i = 0; i < b.length; i++) {
    if (i > 0) sb.write(' ');
    sb.write(b[i].toRadixString(16).padLeft(2, '0').toUpperCase());
  }
  return sb.toString();
}

Sinais decodificar(String linha) {
  final corpo = linha.trim();
  if (!corpo.startsWith(prefixo)) {
    throw FormatException('frame sem prefixo AT+BT_PRM=');
  }
  final hex = corpo.substring(prefixo.length).replaceAll(RegExp(r'\s'), '');
  if (hex.length % 2 != 0) throw FormatException('nibble solto');
  final b = <int>[];
  for (var i = 0; i < hex.length; i += 2) {
    b.add(int.parse(hex.substring(i, i + 2), radix: 16));
  }
  if (b.length != nDados + 1) {
    throw FormatException('frame com ${b.length} bytes, esperados ${nDados + 1}');
  }
  var chk = 0;
  for (var i = 0; i < nDados; i++) {
    chk += b[i];
  }
  if ((chk & 0xFF) != b[nDados]) throw FormatException('checksum nao confere');

  var i = 0;
  int u8() => b[i++];
  int u16() {
    final v = (b[i] << 8) | b[i + 1];
    i += 2;
    return v;
  }

  int u32() {
    var v = 0;
    for (var k = 0; k < 4; k++) {
      v = (v << 8) | b[i++];
    }
    return v;
  }

  final s = Sinais();
  final ver = u8();
  s.verFw = ver >> 4;
  s.verProto = ver & 0x0F;
  i += 1; // reservado
  final estado = u8();
  s.posChave = (estado & 0x01) != 0;
  s.motor = (estado & 0x02) != 0;
  s.gpsValido = (estado & 0x04) != 0;
  i += 1; // reservado
  s.latitude = (u32() - 4294967295) * 1e-7;
  s.longitude = (u32() - 4294967295) * 1e-7;
  s.fix = u8();
  s.hdop = u16() * 0.01;
  s.satelites = u8();
  s.bussolaG = u16();
  s.conexao = u8();
  s.sinalDbm = -u8();
  s.bateriaV = u16() * 0.05;
  s.horimetroMotorH = u32() * 0.05;
  s.combustivelTotalL = u32() * 0.5;
  s.odometroKm = u32() * 0.125;
  s.velocidadeKmh = u16() * 0.1;
  s.rpm = u16() * 0.125;
  s.pedalPct = u8() * 0.4;
  s.torquePct = u8() - 125.0;
  s.cargaMotorPct = u8() * 0.4;
  s.pressaoTurboPsi = u8() * 0.05;
  s.pressaoArAdmPsi = u8() * 0.05;
  s.pressaoOleoMotorKpa = u8() * 4.0;
  s.pressaoOleoTransmKpa = u8() * 16.0;
  s.pressaoCombustivelKpa = u8() * 4.0;
  s.tempOleoMotorC = u16() * 0.03125;
  s.tempAguaC = u8() - 40.0;
  s.tempArAdmC = u8() - 40.0;
  s.tempArAmbC = u8() - 40.0;
  s.tempOleoTransmC = u16() * 0.03125 - 273.0;
  s.tempFluidoHidrC = u8() - 40.0;
  s.tempCombustivelC = u8() - 40.0;
  s.vazaoCombustivelLh = u16() * 0.05;
  s.nivelCombustivelPct = u8() * 0.4;
  s.nivelOleoTransmPct = u8() * 0.4;
  s.nivelFluidoHidrPct = u8() * 0.4;
  final st18 = u8();
  s.falha = status2DeU2(st18 & 0x3);
  s.heliceRadiador = status2DeU2((st18 >> 2) & 0x3);
  s.esteiraElevador = status2DeU2((st18 >> 4) & 0x3);
  s.corteBase = status2DeU2((st18 >> 6) & 0x3);
  s.alturaImplementoPct = u8() * 0.05;
  s.velUnidadeColheitaRpm = u8();
  final st21 = u8();
  s.tomadaForca = status2DeU2(st21 & 0x3);
  s.pilotoAuto = status2DeU2((st21 >> 2) & 0x3);
  s.industria = status2DeU2((st21 >> 4) & 0x3);
  s.descargaGraos = status2DeU2((st21 >> 6) & 0x3);
  i += 1 + 1 + 2; // status22 + status23 + secoes pulverizacao
  s.horimetroElevadorH = u32() * 0.05;
  s.horimetroPilotoH = u32() * 0.05;
  s.pressaoCorteBaseBar = u16() * 0.05;
  s.pressaoPicadorBar = u16() * 0.05;
  s.alturaCorteBase = u16();
  s.velExtratorRpm = u16() * 0.125;
  return s;
}
