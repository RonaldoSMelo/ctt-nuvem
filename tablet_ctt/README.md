# Tablet CTT — concentrador (Flutter web)

Tela do **tablet concentrador** da frente de colheita, em Flutter. Reproduz, num
painel só, a mesma perna já provada com o `bordo` em Rust:

```
equipamentos (colhedora, transbordo, caminhão)
        → tablet (este app: fila local offline-first)
        → ORDS (HTTPS)
        → Oracle
```

## Frame fiel ao manual

Desde a aproximação com a operação real, o app fala o **frame de verdade** do
rastreador BLUE TELEMATICS (protocolo v01, `AT+BT_PRM=<HEX> <checksum>`). O
codec vive em [`lib/frame.dart`](lib/frame.dart) e é o espelho Dart do módulo
Rust `ctt_nuvem::frame` — mesmas escalas do manual (RPM×0,125, veloc×0,1,
tensão×0,05, odômetro×0,125, lat/lon por offset, bitmasks de status) e o mesmo
schema de `carga`.

Como o navegador não tem Bluetooth/TCP, cada máquina simula os **sinais crus**
(CAN/J1939 + GPS + horímetros), **monta o frame em HEX e o decodifica de volta**
(round-trip pelo mesmo codec) antes de emitir — exatamente o que o `aparelho`
e o `bordo` fazem no laboratório. Os campos de **cana** (corte de base, picador,
extrator, esteira elevador, piloto automático) só vêm preenchidos na colhedora;
no transbordo e no caminhão ficam zerados/desligados.

A autenticação do aparelho (`AT+BT_SEED`/`AT+BT_AUTH`) é **segredo do fabricante
e está fora de escopo**: o app só exercita o frame de dados.

## O que a tela faz

- Mostra os **3 equipamentos pareados** (CL-01, TB-01, CA-01) emitindo um frame
  por segundo e exibe **métricas derivadas do próprio frame**: estado
  (COLHENDO/MANOBRA, DESLOCANDO/OCIOSO, VIAJANDO/PARADO), corte de base, velocidade,
  RPM, consumo (L/h), piloto automático, água, combustível, bateria e sinal.
- **Não há KPI de negócio inventado** (tonelada, produtividade t/h, perda, peso
  de caçamba, carga, fila): o rastreador não mede isso. Esses números viriam de
  balança/monitor de produtividade.
- Só enfileira/envia quando o equipamento está **em operação** (motor ligado).
- Mantém uma **fila local** (offline-first; no tablet Android de verdade seria
  SQLite) e envia em **lote ao ORDS**, apagando da fila só quando o POST dá `2xx`.
- O botão **Online/Offline** simula a perda de conexão: offline a fila cresce,
  online ela drena sozinha para o Oracle — o `MERGE` por `id` evita duplicar.

## Como rodar no navegador

Com o Oracle (`oracle26ai`) e o ORDS (`ords26ai`) de pé:

```powershell
cd "C:\repo-local\Telemetria CTT\ctt-nuvem\tablet_ctt"; flutter run -d chrome --web-port=8090
```

Use **exatamente a porta 8090**: o ORDS foi liberado para aceitar essa origem
(CORS). Para ver as leituras chegando no Oracle:

```sql
select equipamento, count(*) from telemetria group by equipamento order by 1;
```

## Sobre o CORS

CORS é uma restrição **do navegador**. No tablet Android (build nativo) o app
fala direto com o ORDS, sem CORS. Para a demonstração no navegador, liberamos a
origem `http://localhost:8090` no ORDS, em
`/etc/ords/config/global/settings.xml` (dentro do container `ords26ai`):

```xml
<entry key="security.cors.origins">http://localhost:8090</entry>
```

Se rodar o Flutter em outra porta, ajuste essa entrada e reinicie o container
(`docker restart ords26ai`).

## Produção

Vale o mesmo que o restante do `ctt-nuvem`: proteger o endpoint com OAuth2 e
colocar TLS (HTTPS de verdade) antes de sair do laboratório.
