# DSE em Rust

Reescrita completa do DSE: um único `.exe`, sem .NET e sem bibliotecas ao lado. Usa a
mesma configuração (`%AppData%\DSE.App`), os mesmos atalhos e o mesmo atualizador da
versão em C#. O que o programa faz está no README da raiz do projeto.

Precisa de Windows 10 ou 11 de 64 bits, [ViGEmBus](https://github.com/nefarius/ViGEmBus) e
[HidHide](https://github.com/nefarius/HidHide) (o assistente do DSE instala os dois).

## Compilar

```
powershell -ExecutionPolicy Bypass -File empacotar.ps1
```

Sai em `..\dist-rust\`. Precisa do Rust (alvo `x86_64-pc-windows-msvc`) e do Build Tools do
Visual Studio.

## Testar

| Comando | O que confere |
|---|---|
| `cargo test` | Leitura, saída, atalhos e configuração iguais aos do C# (`testes/ouro.txt`) |
| `cargo test -- --ignored --nocapture nos_drivers` | O percurso inteiro no ViGEmBus e no HidHide, com um DualShock 4 virtual no papel do aparelho; com os controles de verdade desligados |
| `DSE.App.exe --autoteste <pasta>` | Fotos de cada tela, sem abrir janela |

`DSE_TESTE_NOME=x` deixa uma cópia de teste rodar ao lado de um DSE em uso: ela não assume
controles de verdade nem mexe no HidHide.

## Perfil por programa

O DSE aprende qual perfil você mais usa em cada programa e troca sozinho quando ele vem para a
frente. Desliga em Opções.

- Conta só o tempo com o controle nas mãos, separado por controle. O primeiro favorito sai com
  2 minutos de uso e pelo menos 60% do tempo num perfil.
- Trocar à mão vale até o programa fechar. Com um minuto de uso depois da troca, o perfil escolhido
  vira o novo favorito.
- Ao fechar o programa, volta o perfil de antes. Programa sem favorito não muda nada.
- Fica em `%AppData%\DSE.App\programas.json`, só neste PC: caminho do programa e segundos em cada
  perfil. O registro de diagnóstico não cita os programas. Apagar o arquivo, com o DSE fechado, zera
  o que ele aprendeu.

## Por que gasta pouco

- Uma thread por controle, dormindo até chegar um report; nada é consultado por relógio.
  Sem controle, sobra só a thread da janela: a que decide quais assumir nasce e some a cada recado.
- O caminho de cada report não aloca memória e só escreve no driver quando algo muda (Xbox).
- A janela é desenhada em Win32 puro, e a imagem dela só existe durante a pintura. Escondida,
  solta imagens e fontes.
- As DLLs de imagens, Bluetooth, ícone da bandeja e administrador são carregadas na hora e
  soltas em seguida. A procura por atualização roda num processo à parte, que termina logo.
- Um minuto depois de ir para a bandeja, devolve ao Windows as páginas sem uso.

## Onde está cada coisa

| Arquivo | Papel |
|---|---|
| `src/vigia.rs` | Decide quais controles assumir e como |
| `src/controle.rs` | A thread de cada controle |
| `src/habitos.rs`, `src/programa.rs` | Perfil favorito de cada programa e qual está na frente |
| `src/entrada.rs`, `src/saida.rs` | Formato dos reports do DualShock 4 e do DualSense |
| `src/vigem.rs`, `src/hidhide.rs`, `src/hid.rs`, `src/radio.rs` | Drivers e Bluetooth |
| `src/ui/` | Janela, bandeja, menus e assistente |
