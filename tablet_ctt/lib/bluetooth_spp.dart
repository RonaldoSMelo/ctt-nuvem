// Ponte Dart para o Bluetooth classico (SPP) nativo (ver MainActivity.kt).
// So funciona no Android; nas outras plataformas os metodos falham e o app
// cai no modo simulado.

import 'package:flutter/services.dart';

class DispositivoBt {
  final String nome;
  final String endereco;
  const DispositivoBt(this.nome, this.endereco);
}

/// Evento vindo do nativo: uma linha recebida ou uma mudanca de estado.
class EventoBt {
  final String tipo; // 'linha' | 'estado'
  final String endereco;
  final String? texto; // quando tipo == 'linha'
  final String? estado; // 'conectado' | 'desconectado' | 'erro'
  final String? msg;
  const EventoBt({
    required this.tipo,
    required this.endereco,
    this.texto,
    this.estado,
    this.msg,
  });
}

class BluetoothSpp {
  static const MethodChannel _metodos = MethodChannel('ctt/bt');
  static const EventChannel _eventos = EventChannel('ctt/bt/eventos');

  /// Pede as permissoes de runtime (Android 12+). true se concedidas.
  Future<bool> garantirPermissoes() async =>
      (await _metodos.invokeMethod<bool>('garantirPermissoes')) ?? false;

  /// Bluetooth ligado e disponivel?
  Future<bool> disponivel() async =>
      (await _metodos.invokeMethod<bool>('disponivel')) ?? false;

  /// Dispositivos ja pareados com o celular.
  Future<List<DispositivoBt>> pareados() async {
    final bruto = await _metodos.invokeMethod<List<dynamic>>('listarPareados') ?? [];
    return bruto.map((e) {
      final m = (e as Map);
      return DispositivoBt(m['nome'] as String, m['endereco'] as String);
    }).toList();
  }

  Future<void> conectar(String endereco) =>
      _metodos.invokeMethod('conectar', {'endereco': endereco});

  Future<void> enviar(String endereco, String texto) =>
      _metodos.invokeMethod('enviar', {'endereco': endereco, 'texto': texto});

  Future<void> desconectar(String endereco) =>
      _metodos.invokeMethod('desconectar', {'endereco': endereco});

  /// Fluxo de eventos (linhas recebidas e mudancas de estado).
  Stream<EventoBt> get eventos =>
      _eventos.receiveBroadcastStream().map((e) {
        final m = (e as Map);
        return EventoBt(
          tipo: m['tipo'] as String,
          endereco: m['endereco'] as String,
          texto: m['texto'] as String?,
          estado: m['estado'] as String?,
          msg: m['msg'] as String?,
        );
      });
}
