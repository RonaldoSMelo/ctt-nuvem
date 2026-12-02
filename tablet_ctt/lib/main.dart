// Tablet CTT · concentrador (Flutter web, para demonstracao no navegador).
//
// Agora FIEL AO MANUAL: cada maquina simula os SINAIS CRUS do rastreador
// (CAN/J1939 + GPS + horimetros), monta o frame real `AT+BT_PRM=...` em HEX,
// decodifica de volta (round-trip pelo mesmo codec de `frame.dart`) e envia os
// sinais ao ORDS. O navegador nao recebe Bluetooth/TCP de verdade, entao ele
// simula o aparelho localmente — mas com o MESMO frame e o MESMO schema do
// pipeline Rust (`aparelho`/`bordo`).
//
// NAO ha KPI de negocio inventado (t/h, perda, peso, carga): o aparelho so da
// sinais crus. O painel mostra metricas DERIVADAS do frame (estado, em corte,
// consumo L/h, piloto, deslocamento). Produtividade/peso/carga viriam de
// balanca/monitor de produtividade, que este rastreador nao tem.

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:http/http.dart' as http;

import 'frame.dart';
import 'painel_bluetooth.dart';

const String ordsUrl = 'http://localhost:8080/ords/ctt/telemetria/lote';
const int loteMax = 50;

void main() => runApp(const TabletApp());

class TabletApp extends StatelessWidget {
  const TabletApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Tablet CTT',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        useMaterial3: true,
        colorScheme: ColorScheme.fromSeed(
          seedColor: const Color(0xFF2E7D32),
          brightness: Brightness.dark,
        ),
      ),
      // No Android usamos o Bluetooth real; nas demais plataformas (web,
      // desktop) seguimos no modo simulado, que roda em qualquer lugar.
      home: (!kIsWeb && defaultTargetPlatform == TargetPlatform.android)
          ? const PainelBluetooth()
          : const Painel(),
    );
  }
}

IconData iconeTipo(Tipo t) => switch (t) {
      Tipo.colhedora => Icons.agriculture,
      Tipo.transbordo => Icons.local_shipping,
      Tipo.caminhao => Icons.fire_truck,
    };

/// Uma maquina da frente: mantem o estado acumulado (horimetros, odometro,
/// combustivel) e, a cada passo, devolve os sinais crus — passando pelo frame
/// HEX real (encode + decode) antes de virar `carga`.
class Maquina {
  final String codigo;
  final Tipo tipo;
  final Random _rng = Random();

  double lat;
  double lon;
  int _fase = 0;
  bool _sentido = true;
  int _paradaRestante = 0;
  double _horimetroMotor = 12010.3;
  double _horimetroElevador = 9880.5;
  double _horimetroPiloto = 7540.2;
  double _combustivelTotal = 48210.0;
  double _odometro;
  double _nivelCombustivel;

  Map<String, dynamic> ultima = {};

  Maquina(this.codigo, this.tipo, this._nivelCombustivel, this.lat, this.lon,
      this._odometro);

  double _r(double a, double b) => a + _rng.nextDouble() * (b - a);

  Sinais _parado() {
    final s = Sinais()
      ..posChave = false
      ..motor = false
      ..latitude = lat
      ..longitude = lon
      ..bussolaG = (_rng.nextDouble() * 359).toInt()
      ..sinalDbm = -(70 + _rng.nextInt(15))
      ..bateriaV = _r(12.4, 12.7)
      ..horimetroMotorH = _horimetroMotor
      ..horimetroElevadorH = _horimetroElevador
      ..horimetroPilotoH = _horimetroPiloto
      ..combustivelTotalL = _combustivelTotal
      ..odometroKm = _odometro
      ..nivelCombustivelPct = _nivelCombustivel
      ..nivelFluidoHidrPct = 70
      ..tempAguaC = 60
      ..tempOleoMotorC = 62;
    return s;
  }

  Sinais _proximaSinais(double dtS) {
    if (_paradaRestante == 0 && _rng.nextDouble() < 0.02) {
      _paradaRestante = 5 + _rng.nextInt(6);
    }
    if (_paradaRestante > 0) {
      _paradaRestante--;
      return _parado();
    }

    final s = Sinais()
      ..posChave = true
      ..motor = true
      ..gpsValido = true;

    double vel;
    double rpm;
    double vazao;
    double cargaMotor;

    switch (tipo) {
      case Tipo.colhedora:
        _fase++;
        final colhendo = (_fase % 18) < 15;
        vel = colhendo ? _r(4.5, 6.5) : _r(2.0, 3.5);
        rpm = colhendo ? _r(1950, 2100) : _r(1500, 1750);
        vazao = colhendo ? _r(45, 62) : _r(22, 30);
        cargaMotor = colhendo ? _r(70, 92) : _r(35, 55);
        if (colhendo) {
          _horimetroElevador += dtS / 3600.0;
          _horimetroPiloto += dtS / 3600.0;
          s.corteBase = Status2.ligado;
          s.pilotoAuto = Status2.ligado;
          s.esteiraElevador = Status2.ligado;
        }
        s.pressaoCorteBaseBar = colhendo ? _r(180, 255) : _r(20, 60);
        s.pressaoPicadorBar = colhendo ? _r(150, 210) : _r(15, 40);
        s.velExtratorRpm = colhendo ? _r(850, 1050) : _r(300, 500);
        s.velUnidadeColheitaRpm = colhendo ? 180 + _rng.nextInt(50) : 0;
        s.alturaImplementoPct = colhendo ? _r(8, 35) : _r(40, 70);
      case Tipo.transbordo:
        _fase++;
        if (_fase % 12 < 7) {
          vel = _r(8, 15);
          rpm = _r(1100, 1500);
          vazao = _r(25, 40);
          cargaMotor = _r(40, 65);
        } else {
          vel = 0;
          rpm = _r(850, 1000);
          vazao = _r(8, 12);
          cargaMotor = _r(10, 20);
        }
      case Tipo.caminhao:
        _fase++;
        final ciclo = _fase % 40;
        if (ciclo < 10) {
          vel = _r(45, 65);
          rpm = _r(1300, 1600);
          vazao = _r(30, 45);
          cargaMotor = _r(55, 80);
        } else if (ciclo < 15) {
          vel = 0;
          rpm = _r(650, 780);
          vazao = _r(6, 10);
          cargaMotor = _r(8, 18);
        } else if (ciclo < 18) {
          vel = 0;
          rpm = _r(700, 900);
          vazao = _r(8, 14);
          cargaMotor = _r(15, 30);
        } else if (ciclo < 30) {
          vel = _r(50, 70);
          rpm = _r(1200, 1500);
          vazao = _r(22, 32);
          cargaMotor = _r(30, 50);
        } else {
          vel = 0;
          rpm = _r(650, 780);
          vazao = _r(6, 10);
          cargaMotor = _r(8, 18);
        }
    }

    _horimetroMotor += dtS / 3600.0;
    _combustivelTotal += vazao * dtS / 3600.0;
    _odometro += vel * dtS / 3600.0;
    _nivelCombustivel = (_nivelCombustivel - vazao * 0.0008).clamp(0, 100);

    if (vel > 0.3) {
      final dir = _sentido ? 1.0 : -1.0;
      final passo = vel * 0.0000008 * dir;
      lat += passo;
      lon += passo * 0.5;
      if (_rng.nextDouble() < 0.05) _sentido = !_sentido;
    } else {
      lat += (_rng.nextDouble() - 0.5) * 0.000003;
      lon += (_rng.nextDouble() - 0.5) * 0.000003;
    }

    s
      ..latitude = lat
      ..longitude = lon
      ..fix = 3
      ..hdop = _r(0.6, 1.2)
      ..satelites = 9 + _rng.nextInt(4)
      ..bussolaG = (_rng.nextDouble() * 359).toInt()
      ..conexao = 1
      ..sinalDbm = -(68 + _rng.nextInt(17))
      ..bateriaV = _r(13.1, 13.7)
      ..horimetroMotorH = _horimetroMotor
      ..horimetroElevadorH = _horimetroElevador
      ..horimetroPilotoH = _horimetroPiloto
      ..combustivelTotalL = _combustivelTotal
      ..odometroKm = _odometro
      ..velocidadeKmh = vel
      ..rpm = rpm
      ..pedalPct = (cargaMotor * 0.9).clamp(0, 100)
      ..torquePct = cargaMotor.clamp(0, 125)
      ..cargaMotorPct = cargaMotor
      ..pressaoTurboPsi = _r(8, 22)
      ..pressaoOleoMotorKpa = _r(320, 480)
      ..pressaoCombustivelKpa = _r(350, 560)
      ..tempAguaC = _r(82, 94)
      ..tempOleoMotorC = _r(90, 108)
      ..tempFluidoHidrC = _r(55, 78)
      ..vazaoCombustivelLh = vazao
      ..nivelCombustivelPct = _nivelCombustivel
      ..nivelFluidoHidrPct = _r(60, 80);
    return s;
  }

  /// Gera a proxima leitura passando pelo frame HEX real (encode + decode).
  Map<String, dynamic> proximaLeitura(double dtS) {
    final sinais = _proximaSinais(dtS);
    final hex = codificar(sinais); // frame AT+BT_PRM=... (como o aparelho faria)
    final decodificado = decodificar(hex); // como o bordo faz ao receber
    final carga = decodificado.toCarga(tipo);
    ultima = carga;
    return carga;
  }
}

class Painel extends StatefulWidget {
  const Painel({super.key});

  @override
  State<Painel> createState() => _PainelState();
}

class _PainelState extends State<Painel> {
  final List<Maquina> frota = [
    Maquina('CL-01', Tipo.colhedora, 72, -20.5362606, -50.5546798, 15320),
    Maquina('TB-01', Tipo.transbordo, 85, -20.5361500, -50.5545000, 30110),
    Maquina('CA-01', Tipo.caminhao, 60, -20.5360000, -50.5550000, 148230),
  ];

  final List<Map<String, dynamic>> fila = [];
  final List<String> diario = [];
  bool online = true;
  bool _enviando = false;
  int enviados = 0;
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(const Duration(seconds: 1), (_) => _tick());
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  void _log(String msg) {
    final agora = DateTime.now();
    final hora =
        '${agora.hour.toString().padLeft(2, '0')}:${agora.minute.toString().padLeft(2, '0')}:${agora.second.toString().padLeft(2, '0')}';
    diario.insert(0, '$hora  $msg');
    if (diario.length > 40) diario.removeLast();
  }

  Future<void> _tick() async {
    for (final m in frota) {
      final carga = m.proximaLeitura(1);
      // So grava e envia quando o equipamento esta EM OPERACAO (motor ligado).
      if (carga['em_operacao'] != true) continue;
      fila.add({
        'id': '${m.codigo}-${DateTime.now().microsecondsSinceEpoch}',
        'equipamento': m.codigo,
        'tipo': 'leitura',
        'instante': DateTime.now().toUtc().toIso8601String(),
        'gateway': 'tablet-flutter',
        'carga': carga,
      });
    }
    setState(() {});
    if (online && !_enviando) {
      await _sincronizar();
    }
  }

  Future<void> _sincronizar() async {
    if (fila.isEmpty) return;
    _enviando = true;
    final lote = fila.take(loteMax).toList();
    try {
      final resp = await http
          .post(
            Uri.parse(ordsUrl),
            headers: {'Content-Type': 'application/json'},
            body: jsonEncode(lote),
          )
          .timeout(const Duration(seconds: 6));
      if (resp.statusCode >= 200 && resp.statusCode < 300) {
        setState(() {
          fila.removeRange(0, lote.length);
          enviados += lote.length;
          _log('enviadas ${lote.length} ao ORDS · pendentes ${fila.length}');
        });
      } else {
        setState(() => _log(
            'ORDS respondeu ${resp.statusCode}; segura na fila (${fila.length})'));
      }
    } catch (_) {
      setState(() => _log('sem nuvem; segura na fila (${fila.length})'));
    } finally {
      _enviando = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final texto = Theme.of(context).textTheme;
    return Scaffold(
      appBar: AppBar(title: const Text('Tablet CTT · Concentrador')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          _barraStatus(texto),
          const SizedBox(height: 16),
          Text('Equipamentos pareados', style: texto.titleLarge),
          const SizedBox(height: 8),
          ...frota.map(_cardEquipamento),
          const SizedBox(height: 16),
          Text('Diário de sincronização', style: texto.titleLarge),
          const SizedBox(height: 8),
          Card(
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: diario.isEmpty
                    ? [const Text('aguardando...')]
                    : diario
                        .take(12)
                        .map((l) => Text(l,
                            style: const TextStyle(
                                fontFamily: 'monospace', fontSize: 13)))
                        .toList(),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _barraStatus(TextTheme texto) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Row(
          children: [
            Icon(
              online ? Icons.cloud_done : Icons.cloud_off,
              color: online ? Colors.green : Colors.orange,
              size: 36,
            ),
            const SizedBox(width: 16),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    online
                        ? 'Online · enviando ao ORDS'
                        : 'Offline · acumulando no tablet',
                    style: texto.titleMedium,
                  ),
                  const SizedBox(height: 4),
                  Text('Fila local: ${fila.length} pendente(s)    ·    '
                      'Enviados ao Oracle: $enviados'),
                ],
              ),
            ),
            Switch(
              value: online,
              onChanged: (v) => setState(() {
                online = v;
                _log(v ? 'conexão restabelecida' : 'conexão perdida');
              }),
            ),
          ],
        ),
      ),
    );
  }

  /// KPIs DERIVADOS do frame (sem t/h/peso/carga, que o aparelho nao mede).
  String _kpis(Maquina m) {
    final u = m.ultima;
    if (u.isEmpty) return 'aguardando leitura...';
    if (u['em_operacao'] != true) {
      return 'PARADO · motor desligado · sem gravação/envio';
    }
    final estado = u['estado'] ?? '—';
    final vazao = u['vazao_combustivel_lh'];
    switch (m.tipo) {
      case Tipo.colhedora:
        return '$estado   ·   corte ${u['corte_base']}   ·   '
            '${u['velocidade_kmh']} km/h   ·   $vazao L/h   ·   piloto ${u['piloto_auto']}';
      case Tipo.transbordo:
        return '$estado   ·   ${u['velocidade_kmh']} km/h   ·   '
            '$vazao L/h   ·   odôm ${u['odometro_km']} km';
      case Tipo.caminhao:
        return '$estado   ·   ${u['velocidade_kmh']} km/h   ·   '
            '$vazao L/h   ·   odôm ${u['odometro_km']} km';
    }
  }

  Widget _cardEquipamento(Maquina m) {
    final u = m.ultima;
    final motor = (u['motor'] ?? '—').toString();
    return Card(
      child: ListTile(
        isThreeLine: true,
        leading: Icon(iconeTipo(m.tipo), size: 36),
        title: Text('${m.codigo} · ${rotuloTipo(m.tipo)}'),
        subtitle: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(_kpis(m)),
            const SizedBox(height: 2),
            Text(
              u.isEmpty
                  ? ''
                  : 'RPM ${u['rpm']}   ·   água ${u['temp_agua_c']}°C   ·   '
                      'comb ${u['nivel_combustivel_pct']}%   ·   bat ${u['bateria_v']} V   ·   sinal ${u['sinal_dbm']} dBm',
              style: const TextStyle(fontSize: 12, color: Colors.white60),
            ),
          ],
        ),
        trailing: Chip(
          label: Text(motor),
          backgroundColor:
              motor == 'LIGADO' ? Colors.green.shade700 : Colors.grey.shade700,
        ),
      ),
    );
  }
}
