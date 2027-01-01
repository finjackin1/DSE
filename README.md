# DSE

O DSE faz seu DualShock 4 ou DualSense funcionar em qualquer jogo de PC,
emulando um controle Xbox 360 ou um DualShock 4 virtual. Conecta por USB
ou Bluetooth, reconhece o controle sozinho e não precisa de configuração.

---

## O que ele faz

- **Emulação por perfil**: Xbox 360 (funciona em quase todo jogo de PC)
  ou DualShock 4 (mantém giroscópio, touchpad e lightbar nos jogos que suportam).
- **Troca de perfil na hora**, sem fechar o jogo.
- **Perfil por programa**: aprende qual perfil você mais usa em cada jogo e troca
  sozinho quando ele abre.
- **Vibração dos jogos** repassada ao controle, nos dois perfis, por USB ou
  Bluetooth.
- **Controle da lightbar**: cor fixa por perfil ou repasse da cor que o jogo pedir.
- **Nível de bateria** na tela, com aviso quando está acabando.
- **Desliga o controle** por atalho, como o console faz.
- **Desativa a emulação por controle**, devolvendo o aparelho ao Windows quando
  você quiser usá-lo nativamente (em jogos da Steam com suporte a DualSense, por
  exemplo).
- **Desliga sozinho** o controle esquecido ligado depois de 10 minutos parado.
- **Cabo tem prioridade**: ao plugar o USB num controle que está no Bluetooth, o
  Bluetooth dele é derrubado e o controle segue só pelo cabo, sem conexão
  duplicada para os jogos enxergarem. Vale também se o Bluetooth tentar
  conectar com o cabo já plugado.
- **Lembra cada controle**: o perfil e o modo da luz voltam como você deixou,
  mesmo depois de reiniciar o PC.
- **Atalhos do teclado** (opcionais) para mostrar a janela, trocar o perfil,
  ligar/desligar a emulação e desligar os controles, mesmo com o DSE escondido.
- **Se atualiza sozinho**: avisa quando sai versão nova e instala com um clique.

## Atalhos no controle

| Atalho | O que faz |
|---|---|
| `Share` segurado por 1s | Perfil PlayStation (DualShock 4); se já estiver nele, nada muda |
| `Options` segurado por 1s | Perfil Xbox 360; se já estiver nele, nada muda |
| `PS` segurado por 0,5s e solto | Liga/desliga a emulação daquele controle |
| `PS` segurado por 1s | Desliga o controle (só por Bluetooth), sem mexer na emulação |
| Clique no touchpad + `PS` por 1s | Alterna o LED entre a cor do perfil e a cor que o jogo pedir |

Cada controle guarda o próprio perfil, a luz e se a emulação está ligada, então
dá para usar vários ao mesmo tempo (DualSense e DualShock 4, cada um num perfil
ou com a emulação desligada) sem um atrapalhar o outro.

Os atalhos funcionam em qualquer modo (Xbox, DualShock 4 ou emulação desativada),
por cabo ou Bluetooth, em qualquer controle, enquanto o DSE estiver aberto. Com a
emulação desativada, `Share` ou `Options` por 1s ligam a emulação já no perfil
PlayStation ou Xbox; o `PS` solto liga no último perfil usado.

O `PS` tem dois tempos: aos 0,5s o controle dá um toque suave e fraco ("pode soltar para
alternar a emulação"); se continuar segurando até 1s, ele desliga. O controle
também avisa pelo tato qual atalho pegou: ativar a emulação dá um tremor grave
subindo, desativar dá o mesmo tremor descendo, e a troca do modo do LED dá dois
toques secos. Segurar o `PS` por cerca de 10 segundos desliga o controle, e isso
é do próprio aparelho, não do DSE.

## Perfil por programa

O DSE conta o tempo em que você usa o controle em cada programa, separado por
controle. Com 2 minutos de uso, o perfil mais usado (pelo menos 60% do tempo) vira
o favorito daquele programa, e das próximas vezes o DSE troca sozinho.

- **Trocou à mão?** Sua escolha vale até fechar o programa. Com 1 minuto de uso
  depois da troca, ela vira o novo favorito.
- **Fechou o programa?** Volta o perfil que você usava antes.
- **Programa sem favorito** não muda nada.

O que ele aprende fica só no seu PC, em `%AppData%\DSE.App\programas.json`. Dá para
desligar nas opções, em **Perfil por programa**.

## Na janela

- À esquerda, o **perfil** (Xbox 360, DualShock 4 ou desativar a emulação) e a
  **luz** (cor do perfil ou cor do jogo) do controle escolhido. Teclas `1`, `2`
  e `0` também trocam o perfil.
- À direita, os **controles conectados**, com bateria e botão de desligar
  (Bluetooth), e a imagem do controle: clique no **corpo** para ligar/desligar a
  emulação e no **touchpad** para alternar a luz.
- Sem controle conectado, a janela mostra como parear e abre as configurações de
  Bluetooth do Windows num clique.
- O botão **?** abre a lista completa de atalhos do controle; o botão de
  **opções** abre: iniciar com o Windows (e iniciar mais rápido), iniciar
  minimizado, perfil por programa, procurar atualização e os atalhos do teclado.
- O **X** esconde o DSE na bandeja; segurar o X por 1 segundo fecha de vez.
- Na bandeja, um clique abre a janela e outro clique fecha; o duplo clique só
  abre. O **botão direito** mostra os controles conectados com a bateria
  e dá acesso às opções, à atualização e ao fechar.

---

## Instalação

1. Baixe o zip do DSE na aba [Releases](https://github.com/finjackin1/DSE/releases).
2. Extraia em qualquer pasta e rode o `DSE.App.exe`.
3. Na primeira execução, o assistente instala os drivers que faltarem.

Não há instalador: a pasta é autocontida e pode ficar onde você quiser.

### Como compilar

O DSE é escrito em Rust, na pasta `rust`. Para gerar o seu:

```
git clone https://github.com/finjackin1/DSE.git
cd DSE
powershell -ExecutionPolicy Bypass -File rust\empacotar.ps1
```

O resultado fica em `dist-rust\DSE\DSE.App.exe` (e o zip em `dist-rust\`). Para
apenas rodar em desenvolvimento, dentro da pasta `rust`: `cargo run`. Os testes
rodam com `cargo test`.

Precisa do [Rust](https://rustup.rs) (alvo `x86_64-pc-windows-msvc`) e do
[Build Tools do Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
com a carga de trabalho de C++. O Cargo baixa as dependências sozinho. Mais
detalhes em [rust/README.md](rust/README.md).

A versão anterior, em C#, continua na pasta `src`.

### Requisitos

| Item | Observação |
|---|---|
| Windows 10 ou 11, 64 bits | |
| [ViGEmBus](https://github.com/nefarius/ViGEmBus) | Cria os controles virtuais. O assistente do DSE instala |
| [HidHide](https://github.com/nefarius/HidHide) | Esconde o controle físico para o jogo não ver dois. O assistente instala |

Depois de instalar os drivers pela primeira vez, **reinicie o computador**. O
Windows precisa disso para carregá-los, e sem o reinício a criação do controle
virtual pode falhar.

---

## Limitações conhecidas

- **Segundo dedo do touchpad**: usando um DualSense no perfil DualShock 4, apenas
  um ponto de toque é repassado ao controle virtual. Os dois controles rastreiam
  dois dedos, mas o caminho de decodificação do DualSense encaminha só o
  primeiro. Com um DualShock 4 físico os dois passam normalmente.
- **Desligar o controle** só funciona por Bluetooth. No cabo não existe desligar:
  o USB alimenta o aparelho.
- **Luzes brancas do DualSense**: ao desativar a emulação, o controle volta a ser
  visível para o sistema e a Steam acende o indicador de jogador. É o mesmo
  comportamento de conectar o controle sem o DSE.
- A emulação é de Xbox 360 ou DualShock 4; não existe perfil DualSense. Para jogos com
  suporte nativo a DualSense, desative a emulação daquele controle e use-o direto.

---

## Atualização

O DSE consulta as releases deste repositório no prazo escolhido nas opções
(todo dia, toda semana, que é o padrão, todo mês ou nunca), e também quando você
clica em **Procurar agora**. Se houver versão nova, aparece um aviso na bandeja e
uma seta verde na barra de título; ele não interrompe o jogo com perguntas.

Ao clicar no aviso, o DSE pergunta se pode atualizar:

- **Sim**: baixa o zip da release, confere o tamanho e o SHA-256 publicados pelo
  GitHub, pede permissão de administrador, fecha, troca os arquivos e abre de
  novo na versão nova. Perfis, luzes, atalhos e opções são mantidos.
- **Não**: aquela versão deixa de ser avisada (dá pra instalar depois pelo
  **Procurar agora**).

Essa consulta e o download são os únicos acessos à internet do programa; ele
não envia nada sobre você ou sobre o seu uso, e falha em silêncio se não houver
conexão. Quem preferir pode escolher **nunca** e atualizar à mão pela aba
Releases.

## Relatando um problema

O DSE tem um log de diagnóstico desligado por padrão. Para ativá-lo, crie um
arquivo (ou pasta) vazio chamado `log` na mesma pasta do `DSE.App.exe`, reproduza
o problema e anexe o `dse.log` que aparecer ali. O log recomeça a cada execução e
não é gravado enquanto o marcador não existir.

Ele registra conexões, trocas de perfil e falhas — nada sobre o que você joga ou
digita.

---

## Como foi feito

O DSE foi desenvolvido com apoio de inteligência artificial: o código foi escrito
em conversa com o Claude, da Anthropic (no Claude Code). As decisões de projeto, o desenho da
interface, os testes em hardware real (DualShock 4 e DualSense, por USB e
Bluetooth) e o rumo de cada funcionalidade são de [finjackin](https://github.com/finjackin1).

---

## Licença

Copyright © 2026 finjackin.

O DSE é software livre, distribuído sob a GNU General Public License v3.0.
Os termos completos estão em [LICENSE](LICENSE). Você pode usar, estudar,
modificar e redistribuir o programa; se distribuir uma versão modificada, ela
precisa vir também sob a GPLv3, com o código-fonte disponível.

As bibliotecas e drivers de terceiros usados pelo DSE, com suas respectivas
licenças, estão listados em
[rust/THIRD-PARTY-NOTICES.txt](rust/THIRD-PARTY-NOTICES.txt) (no zip da release, é o
`THIRD-PARTY-NOTICES.txt` ao lado do programa). Os da versão antiga, em C#, continuam
em [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
