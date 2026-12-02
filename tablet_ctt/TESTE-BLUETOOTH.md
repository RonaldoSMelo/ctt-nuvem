# Teste do Bluetooth: notebook (rastreador) ⇄ celular (tablet)

Este teste usa o **notebook no papel do rastreador** e o **celular rodando o app**
(`Tablet CTT`), falando por **Bluetooth clássico (SPP)**. O notebook roda o
simulador sobre uma **porta COM Bluetooth de entrada** do Windows; o celular
conecta nessa porta por Bluetooth e recebe o frame real.

```
notebook: aparelho_serial  →  porta COM Bluetooth (SPP server)
                                   ))) Bluetooth (((
celular:  app Tablet CTT (SPP client) → decodifica o frame → painel + ORDS
```

> O app faz o papel do **bordo** (tablet): o rastreador manda `AT+BT_SEED` ao
> conectar e o app responde o handshake, depois pede `AT_BT_PRM_START` e passa a
> receber os frames `AT+BT_PRM=`. A autenticação é **stub** (sem a chave de
> empresa do fabricante).

## 1. Parear celular e notebook
Nas configurações de Bluetooth do **celular**, pareie com o **notebook** (e
aceite o código nos dois lados). Deixe o Bluetooth ligado nos dois.

## 2. Criar a porta COM Bluetooth de ENTRADA (no Windows)
1. Painel de Controle → **Dispositivos e Impressoras** → clique com o direito no
   ícone do Bluetooth do PC → **Configurações do Bluetooth** (ou:
   Configurações → Bluetooth → **Mais opções de Bluetooth**).
2. Aba **Portas COM** → **Adicionar…** → escolha **De entrada** (o dispositivo
   inicia a conexão) → OK.
3. Anote a porta criada, por exemplo **COM5**.

## 3. Rodar o simulador no notebook
No `ctt-nuvem`, apontando para a COM criada:

```powershell
cd "C:\repo-local\Telemetria CTT\ctt-nuvem"; cargo run --bin aparelho_serial -- --porta COM5 --codigo CL-01
```

- `--porta` é obrigatório (a COM do passo 2).
- `--codigo` define o tipo simulado: `CL-01` (colhedora, preenche os campos de
  cana), `TB-01` (transbordo) ou `CA-01` (caminhão). Padrão `CL-01`.
- `--intervalo` segundos entre frames (padrão 1).

Ele imprime *"aguardando o celular conectar…"* e reenvia a `SEED` até o celular
entrar — então **deixe rodando** e vá para o passo 4.

## 4. No celular
1. Instale o `app-release.apk` (ative *fontes desconhecidas* se pedir).
2. Abra **Tablet CTT** — no Android ele abre direto no **painel Bluetooth** e
   pede a permissão de Bluetooth (conceda).
3. O notebook aparece na lista de **pareados**. Toque em **Conectar**.
4. O cartão mostra o handshake (*aguardando SEED → autenticando → recebendo*) e,
   em operação, os valores do frame: estado, velocidade, RPM, corte de base,
   vazão. A linha de baixo mostra o contador de frames e o último `AT+BT_PRM=`.

> **Rótulo do tipo**: o app deriva o tipo/estado do **nome Bluetooth do
> dispositivo** (aqui, o nome do notebook), então o rótulo pode sair como
> "caminhao" — mas os **dados do frame são os reais** (inclusive os campos de
> cana quando o simulador roda com `--codigo CL-01`).

## 5. (Opcional) Enviar ao ORDS pela rede
O celular **não** enxerga `localhost`. Para mandar ao Oracle:
1. Descubra o IP do notebook na rede (`ipconfig` → IPv4, ex.: `192.168.0.10`).
2. No app, ajuste a **URL do ORDS** para
   `http://SEU_IP:8080/ords/ctt/telemetria/lote` e ligue o botão **ORDS**.
3. Libere a porta **8080** no firewall do Windows (entrada) e confirme que o
   container `ords26ai` está de pé. Como é app nativo, **não há CORS**.
Para testar só o Bluetooth, deixe o ORDS **desligado**: a fila apenas acumula.

## Recompilar o APK
```powershell
cd "C:\repo-local\Telemetria CTT\ctt-nuvem\tablet_ctt"; flutter build apk --release
```
APK em `build\app\outputs\flutter-apk\app-release.apk`.

## Limitações
- Não dá para testar o Bluetooth no navegador/web — só no APK Android.
- O handshake usa chave **stub** (o cálculo real é segredo do fabricante).
- No rastreador de verdade, o app conecta direto nele (mesmo protocolo); troca-se
  só o dispositivo pareado — o simulador serial é só para o teste no notebook.
