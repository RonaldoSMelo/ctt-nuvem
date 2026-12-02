package com.ctt.tablet_ctt

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothSocket
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodChannel
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * Ponte nativa de Bluetooth classico (SPP/RFCOMM) para o app do tablet.
 *
 * O app e o CLIENTE: conecta num dispositivo ja pareado (o rastreador — ou, no
 * teste, o notebook), le as linhas que chegam e escreve as respostas do
 * handshake. A decodificacao do frame e o handshake ficam no lado Dart.
 *
 * Canais:
 *  - MethodChannel "ctt/bt": garantirPermissoes, disponivel, listarPareados,
 *    conectar(endereco), enviar(endereco, texto), desconectar(endereco)
 *  - EventChannel  "ctt/bt/eventos": {tipo:"linha"|"estado", endereco, ...}
 */
class MainActivity : FlutterActivity() {
    private val canalMetodos = "ctt/bt"
    private val canalEventos = "ctt/bt/eventos"
    private val sppUuid: UUID = UUID.fromString("00001101-0000-1000-8000-00805F9B34FB")
    private val codigoPermissao = 7701

    private var eventos: EventChannel.EventSink? = null
    private val principal = Handler(Looper.getMainLooper())
    private var permissaoPendente: MethodChannel.Result? = null

    private class Conexao(val socket: BluetoothSocket, val saida: OutputStream) {
        @Volatile var ativo = true
    }
    private val conexoes = ConcurrentHashMap<String, Conexao>()

    @SuppressLint("MissingPermission")
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)

        EventChannel(flutterEngine.dartExecutor.binaryMessenger, canalEventos).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(args: Any?, sink: EventChannel.EventSink?) {
                    eventos = sink
                }
                override fun onCancel(args: Any?) {
                    eventos = null
                }
            }
        )

        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, canalMetodos).setMethodCallHandler { chamada, resultado ->
            when (chamada.method) {
                "garantirPermissoes" -> garantirPermissoes(resultado)
                "disponivel" -> {
                    val ad = BluetoothAdapter.getDefaultAdapter()
                    resultado.success(ad != null && ad.isEnabled)
                }
                "listarPareados" -> {
                    try {
                        val ad = BluetoothAdapter.getDefaultAdapter()
                        if (ad == null) {
                            resultado.success(emptyList<Map<String, String>>())
                        } else {
                            val lista = ad.bondedDevices.map {
                                mapOf("nome" to (it.name ?: it.address), "endereco" to it.address)
                            }
                            resultado.success(lista)
                        }
                    } catch (e: SecurityException) {
                        resultado.error("permissao", e.message, null)
                    }
                }
                "conectar" -> {
                    val endereco = chamada.argument<String>("endereco")
                    if (endereco == null) {
                        resultado.error("arg", "endereco nulo", null)
                    } else {
                        conectar(endereco, resultado)
                    }
                }
                "enviar" -> {
                    val endereco = chamada.argument<String>("endereco")
                    val texto = chamada.argument<String>("texto") ?: ""
                    val c = conexoes[endereco]
                    if (c == null) {
                        resultado.error("semconexao", "nao conectado a $endereco", null)
                    } else {
                        try {
                            c.saida.write((texto + "\r\n").toByteArray(Charsets.US_ASCII))
                            c.saida.flush()
                            resultado.success(null)
                        } catch (e: Exception) {
                            resultado.error("envio", e.message, null)
                        }
                    }
                }
                "desconectar" -> {
                    desconectar(chamada.argument<String>("endereco"))
                    resultado.success(null)
                }
                else -> resultado.notImplemented()
            }
        }
    }

    private fun garantirPermissoes(resultado: MethodChannel.Result) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            resultado.success(true)
            return
        }
        val faltando = listOf(
            android.Manifest.permission.BLUETOOTH_CONNECT,
            android.Manifest.permission.BLUETOOTH_SCAN,
        ).filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (faltando.isEmpty()) {
            resultado.success(true)
        } else {
            permissaoPendente = resultado
            requestPermissions(faltando.toTypedArray(), codigoPermissao)
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == codigoPermissao) {
            val ok = grantResults.isNotEmpty() && grantResults.all { it == PackageManager.PERMISSION_GRANTED }
            permissaoPendente?.success(ok)
            permissaoPendente = null
        }
    }

    @SuppressLint("MissingPermission")
    private fun conectar(endereco: String, resultado: MethodChannel.Result) {
        Thread {
            try {
                val ad = BluetoothAdapter.getDefaultAdapter()
                    ?: throw IllegalStateException("sem adaptador Bluetooth")
                val dispositivo: BluetoothDevice = ad.getRemoteDevice(endereco)
                ad.cancelDiscovery()
                val socket = dispositivo.createRfcommSocketToServiceRecord(sppUuid)
                socket.connect()
                val conexao = Conexao(socket, socket.outputStream)
                conexoes[endereco] = conexao
                principal.post { resultado.success(null) }
                emitirEstado(endereco, "conectado", null)
                lerLoop(endereco, socket.inputStream, conexao)
            } catch (e: Exception) {
                conexoes.remove(endereco)
                principal.post { resultado.error("conexao", e.message, null) }
                emitirEstado(endereco, "erro", e.message)
            }
        }.start()
    }

    private fun lerLoop(endereco: String, entrada: InputStream, conexao: Conexao) {
        val buffer = ByteArray(1024)
        val linha = StringBuilder()
        try {
            while (conexao.ativo) {
                val n = entrada.read(buffer)
                if (n < 0) break
                for (i in 0 until n) {
                    val ch = buffer[i].toInt().toChar()
                    when (ch) {
                        '\n' -> {
                            val t = linha.toString().trim()
                            linha.setLength(0)
                            if (t.isNotEmpty()) emitirLinha(endereco, t)
                        }
                        '\r' -> {}
                        else -> linha.append(ch)
                    }
                }
            }
        } catch (_: Exception) {
            // conexao caiu; tratada no finally
        } finally {
            desconectar(endereco)
            emitirEstado(endereco, "desconectado", null)
        }
    }

    private fun desconectar(endereco: String?) {
        val c = conexoes.remove(endereco) ?: return
        c.ativo = false
        try { c.socket.close() } catch (_: Exception) {}
    }

    private fun emitirLinha(endereco: String, texto: String) {
        principal.post {
            eventos?.success(mapOf("tipo" to "linha", "endereco" to endereco, "texto" to texto))
        }
    }

    private fun emitirEstado(endereco: String, estado: String, msg: String?) {
        principal.post {
            eventos?.success(mapOf("tipo" to "estado", "endereco" to endereco, "estado" to estado, "msg" to msg))
        }
    }

    override fun onDestroy() {
        for (endereco in conexoes.keys.toList()) desconectar(endereco)
        super.onDestroy()
    }
}
