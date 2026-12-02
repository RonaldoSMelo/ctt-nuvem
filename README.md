# CTT Nuvem — perna até o Oracle

Projeto novo da telemetria CTT. Reaproveita o **CTT Lab** (simulador das três
máquinas, decodificação J1939 e o gateway com fila SQLite offline-first) e
acrescenta a única parte que faltava do desenho: levar a telemetria até o
**Oracle**, pelo **ORDS** sobre HTTPS, **sem MQTT**.

```
Equipamentos → gateway (CTT Lab, fila SQLite) → POST HTTPS → ORDS → Oracle
```

O bordo manda as mensagens em lote (JSON) para o ORDS e só apaga da fila depois
do `2xx`. Cada mensagem tem um `id` único gerado pelo gateway (ex.:
`TB-01-R000001`), e o ORDS faz `MERGE` por esse `id`, então reenviar um lote
nunca duplica.

## Infra local (Docker)

- `oracle26ai` — banco Oracle, `127.0.0.1:1521/FREEPDB1`.
- `ords26ai` — ORDS em `http://localhost:8080/ords/`.

## Passos

1. Subir o ORDS: `docker start ords26ai` (o banco `oracle26ai` já deve estar no ar).
2. Criar o schema dono da telemetria (ver abaixo) e rodar `sql/01-tabela.sql`.
3. Publicar o módulo REST: `sql/02-modulo-ords.sql`.
4. Testar o POST com `curl` (exemplo no fim).

Os scripts `01` e `02` rodam **conectado como o schema dono** (ex.: `CTT`).

## Endpoint

`POST http://localhost:8080/ords/ctt/telemetria/lote`

Corpo: um array JSON de mensagens do gateway (resumos e eventos). Resposta:
`{"gravados": N}` com `201`.

### Exemplo de teste

```powershell
curl -X POST http://localhost:8080/ords/ctt/telemetria/lote -H "Content-Type: application/json" -d '[{\"id\":\"TB-01-R000001\",\"equipamento\":\"TB-01\",\"tipo\":\"resumo\",\"instante\":\"2026-12-01T13:00:00.000Z\",\"gateway\":\"gw-tb01\",\"sinais\":{\"rpm\":{\"media\":1500}}}]'
```

## Segurança

Para o teste local o endpoint fica aberto (`p_auto_rest_auth => false`). Antes de
qualquer uso de verdade, protegê-lo com OAuth2 (client credentials): o bordo
guarda `client_id`/`client_secret`, pega um token e o envia no cabeçalho. Sem
token, o ORDS recusa.
