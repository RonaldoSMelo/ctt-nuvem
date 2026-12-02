// Painel do tablet no Android: conecta por Bluetooth (SPP) ao rastreador — ou,
// no teste, ao notebook rodando o simulador — faz o handshake do manual,
// decodifica o frame real e envia os sinais crus ao ORDS (fila offline-first).
//
// O app faz o papel do "bordo" (tablet): o dispositivo manda AT+BT_SEED ao
// conectar e o app responde o handshake, depois pede AT_BT_PRM_START e passa a
// receber os frames AT+BT_PRM=.

import 'dart:async';

import 'package:flutter/material.dart';

import 'bluetooth_spp.dart';
import 'frame.dart';
import 'sincronizador.dart';

// Chave-stub (NAO e o calculo real da chave de empresa do fabricante).
const String authStub = '0000000000000000';
const String codUser = '0000000000000001';

enum FaseHandshake { aguardandoSeed, autenticando, recebendo }

/// Estado de um dispositivo conectado.
class _Equipamento {
  final String nome;
  final String endereco;
  final Tipo tipo;
  FaseHandshake fase = FaseHandshake.aguardandoSeed;
  bool conectado = false;
  String? ultimaLinha;
  Map<String, dynamic>? ultima;
  int frames = 0;

  _Equipamento(this.nome, this.endereco) : tipo = tipoDoCodigo(nome);
}

class PainelBluetooth extends StatefulWidget {
  const PainelBluetooth({super.key});

  @override
  State<PainelBluetooth> createState() => _PainelBluetoothState();
}

class _PainelBluetoothState extends State<PainelBluetooth> {
  final BluetoothSpp _bt = BluetoothSpp();
  final List<DispositivoBt> _pareados = [];
  final Map<String, _Equipamento> _equipamentos = {};
  final List<String> _diario = [];
  final TextEditingController _urlCtrl = TextEditingController(
    text: 'http://192.168.0.10:8080/ords/ctt/telemetria/lote',
  );

  late final Sincronizador _sync;
  StreamSubscription<EventoBt>? _assinatura;
  Timer? _timer;
  String _situacao = 'iniciando...';

  @override
  void initState() {
    super.initState();
    _sync = Sincronizador(url: _urlCtrl.text, log: _log);
    _sync.online = false; // liga depois de configurar a URL
    _assinatura = _bt.eventos.listen(_aoEvento);
    _timer = Timer.periodic(const Duration(seconds: 2), (_) {
      _sync.sincronizar();
      if (mounted) setState(() {});
    });
    _iniciar();
  }

  @override
  void dispose() {
    _timer?.cancel();
    _assinatura?.cancel();
    for (final e in _equipamentos.values) {
      _bt.desconectar(e.endereco);
    }
    _urlCtrl.dispose();
    super.dispose();
  }

  Future<void> _iniciar() async {
    try {
      final permitido = await _bt.garantirPermissoes();
      if (!permitido) {
        setState(() => _situacao = 'permissao de Bluetooth negada');
        return;
      }
      final ligado = await _bt.disponivel();
      if (!ligado) {
        setState(() => _situacao = 'ligue o Bluetooth e toque em Atualizar');
        return;
      }
      await _atualizarPareados();
    } catch (e) {
      setState(() => _situacao = 'erro ao iniciar Bluetooth: $e');
    }
  }

  Future<void> _atualizarPareados() async {
    try {
      final lista = await _bt.pareados();
      setState(() {
        _pareados
          ..clear()
          ..addAll(lista);
        _situacao = lista.isEmpty
            ? 'nenhum dispositivo pareado — pareie o notebook/rastreador nas configuracoes'
            : '${lista.length} dispositivo(s) pareado(s)';
      });
    } catch (e) {
      setState(() => _situacao = 'erro ao listar pareados: $e');
    }
  }

  void _log(String msg) {
    final agora = DateTime.now();
    String dois(int v) => v.toString().padLeft(2, '0');
    _diario.insert(0, '${dois(agora.hour)}:${dois(agora.minute)}:${dois(agora.second)}  $msg');
    if (_diario.length > 60) _diario.removeLast();
  }

  Future<void> _conectar(DispositivoBt d) async {
    _equipamentos[d.endereco] = _Equipamento(d.nome, d.endereco);
    _log('conectando em ${d.nome}...');
    setState(() {});
    try {
      await _bt.conectar(d.endereco);
    } catch (e) {
      _log('falha ao conectar em ${d.nome}: $e');
      _equipamentos.remove(d.endereco);
      setState(() {});
    }
  }

  Future<void> _desconectar(String endereco) async {
    await _bt.desconectar(endereco);
    _equipamentos.remove(endereco);
    setState(() {});
  }

  void _aoEvento(EventoBt ev) {
    final eq = _equipamentos[ev.endereco];
    if (ev.tipo == 'estado') {
      if (eq != null) {
        eq.conectado = ev.estado == 'conectado';
        if (ev.estado == 'conectado') {
          eq.fase = FaseHandshake.aguardandoSeed;
          _log('${eq.nome} conectado · aguardando handshake');
        } else if (ev.estado == 'desconectado') {
          _log('${eq.nome} desconectado');
        } else if (ev.estado == 'erro') {
          _log('${eq.nome} erro: ${ev.msg ?? ""}');
        }
      }
      setState(() {});
      return;
    }

    // tipo == 'linha'
    final linha = ev.texto ?? '';
    if (eq == null) return;
    eq.ultimaLinha = linha;
    _tratarLinha(eq, linha);
    setState(() {});
  }

  void _tratarLinha(_Equipamento eq, String linha) {
    if (linha.startsWith('AT+BT_SEED')) {
      eq.fase = FaseHandshake.autenticando;
      _bt.enviar(eq.endereco, 'AT+BT_AUTH=$authStub');
      return;
    }
    if (linha.startsWith('AT+BT_AUTH_OK')) {
      _bt.enviar(eq.endereco, 'AT+BT_COD_USER=$codUser');
      return;
    }
    if (linha.startsWith('AT+BT_COD_USER_OK')) {
      _bt.enviar(eq.endereco, 'AT_BT_PRM_START');
      eq.fase = FaseHandshake.recebendo;
      _log('${eq.nome} autenticado · recebendo frames');
      return;
    }
    if (linha.startsWith(prefixo)) {
      try {
        final sinais = decodificar(linha);
        eq.frames++;
        if (!sinais.emOperacao) return; // so grava/envia em operacao
        final carga = sinais.toCarga(eq.tipo);
        eq.ultima = carga;
        _sync.enfileirar({
          'id': '${eq.nome}-${DateTime.now().microsecondsSinceEpoch}',
          'equipamento': eq.nome,
          'tipo': 'leitura',
          'instante': DateTime.now().toUtc().toIso8601String(),
          'gateway': 'tablet-bt',
          'carga': carga,
        });
      } catch (e) {
        _log('${eq.nome} frame descartado: $e');
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final texto = Theme.of(context).textTheme;
    return Scaffold(
      appBar: AppBar(
        title: const Text('Tablet CTT · Bluetooth'),
        actions: [
          IconButton(
            tooltip: 'Atualizar pareados',
            onPressed: _iniciar,
            icon: const Icon(Icons.refresh),
          ),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          _barraOrds(texto),
          const SizedBox(height: 12),
          Text('Situação: $_situacao'),
          const SizedBox(height: 16),
          Text('Dispositivos pareados', style: texto.titleLarge),
          const SizedBox(height: 8),
          if (_pareados.isEmpty)
            const Card(
              child: Padding(
                padding: EdgeInsets.all(12),
                child: Text(
                  'Nenhum pareado. Pareie o notebook (ou o rastreador) nas '
                  'configurações de Bluetooth do celular e toque em Atualizar.',
                ),
              ),
            ),
          ..._pareados.map(_cardPareado),
          const SizedBox(height: 16),
          Text('Diário', style: texto.titleLarge),
          const SizedBox(height: 8),
          Card(
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: _diario.isEmpty
                    ? [const Text('aguardando...')]
                    : _diario
                        .take(14)
                        .map((l) => Text(l,
                            style: const TextStyle(fontFamily: 'monospace', fontSize: 12)))
                        .toList(),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _barraOrds(TextTheme texto) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(_sync.online ? Icons.cloud_done : Icons.cloud_off,
                    color: _sync.online ? Colors.green : Colors.orange),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    _sync.online
                        ? 'Enviando ao ORDS · fila ${_sync.pendentes} · enviados ${_sync.enviados}'
                        : 'ORDS desligado · fila ${_sync.pendentes} (teste só do Bluetooth)',
                  ),
                ),
                Switch(
                  value: _sync.online,
                  onChanged: (v) => setState(() {
                    _sync.online = v;
                    _sync.url = _urlCtrl.text;
                    _log(v ? 'ORDS ligado' : 'ORDS desligado');
                  }),
                ),
              ],
            ),
            TextField(
              controller: _urlCtrl,
              decoration: const InputDecoration(
                labelText: 'URL do ORDS (use o IP do notebook, não localhost)',
                isDense: true,
              ),
              onChanged: (v) => _sync.url = v,
            ),
          ],
        ),
      ),
    );
  }

  Widget _cardPareado(DispositivoBt d) {
    final eq = _equipamentos[d.endereco];
    final conectado = eq?.conectado ?? false;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(conectado ? Icons.bluetooth_connected : Icons.bluetooth,
                    color: conectado ? Colors.blue : Colors.grey),
                const SizedBox(width: 8),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(d.nome, style: const TextStyle(fontWeight: FontWeight.bold)),
                      Text(d.endereco, style: const TextStyle(fontSize: 11, color: Colors.grey)),
                    ],
                  ),
                ),
                if (eq == null)
                  FilledButton(onPressed: () => _conectar(d), child: const Text('Conectar'))
                else
                  OutlinedButton(
                    onPressed: () => _desconectar(d.endereco),
                    child: const Text('Desconectar'),
                  ),
              ],
            ),
            if (eq != null) ...[
              const SizedBox(height: 8),
              Text(_resumo(eq)),
              if (eq.ultimaLinha != null)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    'frames ${eq.frames} · último: ${_recorta(eq.ultimaLinha!)}',
                    style: const TextStyle(fontSize: 11, color: Colors.white54),
                  ),
                ),
            ],
          ],
        ),
      ),
    );
  }

  String _resumo(_Equipamento eq) {
    if (!eq.conectado) return 'desconectado';
    switch (eq.fase) {
      case FaseHandshake.aguardandoSeed:
        return 'handshake: aguardando AT+BT_SEED...';
      case FaseHandshake.autenticando:
        return 'handshake: autenticando...';
      case FaseHandshake.recebendo:
        final u = eq.ultima;
        if (u == null) return 'recebendo (sem operação ainda)';
        return '${u['estado']} · ${u['velocidade_kmh']} km/h · ${u['rpm']} rpm · '
            'corte ${u['corte_base']} · ${u['vazao_combustivel_lh']} L/h';
    }
  }

  String _recorta(String s) => s.length <= 48 ? s : '${s.substring(0, 48)}…';
}
