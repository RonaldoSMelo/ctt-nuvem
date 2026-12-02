// Fila offline-first + envio em lote ao ORDS. So apaga da fila no 2xx; o
// MERGE por `id` no ORDS evita duplicar em reenvio. A URL e configuravel
// porque o celular nao enxerga o `localhost` do notebook.

import 'dart:convert';
import 'package:http/http.dart' as http;

const int loteMax = 50;

class Sincronizador {
  final List<Map<String, dynamic>> fila = [];
  int enviados = 0;
  bool online = true;
  String url;
  final void Function(String) log;
  bool _enviando = false;

  Sincronizador({required this.url, required this.log});

  int get pendentes => fila.length;

  void enfileirar(Map<String, dynamic> envelope) => fila.add(envelope);

  Future<void> sincronizar() async {
    if (!online || _enviando || fila.isEmpty || url.trim().isEmpty) return;
    _enviando = true;
    final lote = fila.take(loteMax).toList();
    try {
      final resp = await http
          .post(
            Uri.parse(url.trim()),
            headers: {'Content-Type': 'application/json'},
            body: jsonEncode(lote),
          )
          .timeout(const Duration(seconds: 8));
      if (resp.statusCode >= 200 && resp.statusCode < 300) {
        fila.removeRange(0, lote.length);
        enviados += lote.length;
        log('enviadas ${lote.length} ao ORDS · pendentes ${fila.length}');
      } else {
        log('ORDS respondeu ${resp.statusCode}; segura na fila (${fila.length})');
      }
    } catch (_) {
      log('sem nuvem; segura na fila (${fila.length})');
    } finally {
      _enviando = false;
    }
  }
}
