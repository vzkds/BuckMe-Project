<p align="center">
  <img src="docs/images/banner.jpg" alt="BuckMe no PC e no celular, com o mascote em cima de pilhas de dinheiro" width="100%">
</p>

<p align="center">
  <b><a href="https://github.com/vzkds/BuckMe-Project/releases/latest">Baixar</a></b> ·
  <a href="#o-que-ele-faz">O que ele faz</a> ·
  <a href="#onde-ficam-os-seus-dados">Seus dados</a> ·
  <a href="CONTRIBUTING.md">Participar</a> ·
  <a href="README.md">English</a>
</p>

O BuckMe é um app de finanças pessoais para o PC e o celular, com o visual do BuckMe, o app de banco do *GTA VI*. Você anota o que entra e o que sai, e ele mostra quanto ainda dá para gastar, quais contas vêm por aí e para onde foi o dinheiro. O humor do mascote acompanha o seu saldo.

É de graça, não tem anúncio e não pede cadastro.

<p align="center">
  <img src="docs/images/desktop.gif" alt="Uma despesa sendo anotada no PC, depois o painel, as faturas, as categorias e o tema escuro" width="720">
  <br><br>
  <img src="docs/images/phone.gif" alt="Uma despesa sendo anotada no celular, depois as faturas, os limites e o tema escuro" width="280">
</p>

## O que ele faz

- **Banco e dinheiro na mão, separados.** Quantas contas você quiser, transferência entre elas e correção de saldo.
- **Faturas.** Parcelas e contas futuras, mês a mês. O saldo só muda quando você paga.
- **Limites.** Você escolhe quanto gastar em cada categoria. O que sobra vai para o mês seguinte, e o que passa também.
- **O mês em frases simples.** O que passou do limite, o que mais pesou e quanto ainda dá para gastar.
- **22 moedas**, com bitcoin, cotação que se atualiza sozinha e conversor. Por enquanto, só no PC.
- **11 idiomas.** Português, inglês, espanhol, francês, alemão, italiano, turco, russo, ucraniano, japonês e chinês. O app começa no idioma do aparelho, e dá para trocar nas Configurações.
- **Um mascote com metas.** Você decide com quanto dinheiro ele fica quebrado, apertado, de boa ou cheio da grana.
- **Tema claro e escuro**, busca, filtros, gráficos e CSV para importar e exportar.

As imagens do app estão no [README em inglês](README.md#on-the-pc). Todos os valores nelas são inventados.

## Baixar

| Aparelho | Arquivo |
| --- | --- |
| Windows 10 ou 11, 64 bits | [`BuckMe-Windows.exe`](https://github.com/vzkds/BuckMe-Project/releases/latest/download/BuckMe-Windows.exe) |
| Android 8 ou mais novo (ARM64, x86 e x64) | [`BuckMe-Android.apk`](https://github.com/vzkds/BuckMe-Project/releases/latest/download/BuckMe-Android.apk) |

No Windows não precisa instalar: é só abrir o arquivo. O Windows e o Android avisam que o app não vem de uma loja. Os dois arquivos são montados pelo [GitHub Actions](https://github.com/vzkds/BuckMe-Project/actions) com o código deste repositório.

Para atualizar, coloque a versão nova por cima da antiga: seus dados continuam no lugar. O app avisa quando sai uma versão nova e abre a página dela, mas nunca baixa nada sozinho.

## Onde ficam os seus dados

Eles nunca passam por um servidor nosso. Na primeira vez, você escolhe:

| | Como funciona |
| --- | --- |
| **Só no aparelho** | Um arquivo no PC ou no celular. Você exporta de um e importa no outro |
| **Online** | Um banco PostgreSQL seu, igual em todos os aparelhos. Sem internet ele continua funcionando, e pergunta antes de enviar o que você fez nesse tempo |

No modo online serve qualquer PostgreSQL: cole a conexão uma vez e o app cria as tabelas. Ela fica no Gerenciador de Credenciais do Windows ou protegida pelo cofre do Android, nunca num arquivo aberto.

## Participar

Correções, traduções e versões para macOS, Linux e iPhone são bem-vindas. Um idioma novo é um arquivo JSON. O código e os commits são em inglês. Comece pelo [CONTRIBUTING.md](CONTRIBUTING.md) ou [abra uma issue](https://github.com/vzkds/BuckMe-Project/issues) para contar um problema ou dar uma ideia.

## Licença

[PolyForm Noncommercial 1.0.0](LICENSE.md): pode usar, mudar e compartilhar de graça, mas não para fins comerciais. Há uma [permissão a mais](NOTICE.md#additional-permission-for-businesses): empresas e autônomos também podem usar o BuckMe, de graça, para controlar as próprias finanças. Vender o app, ou cobrar por ele, continua proibido.

É um projeto de fã. O nome, o logo e o mascote do BuckMe são da Rockstar Games e da Take-Two Interactive, que não têm nenhuma ligação com ele, e a licença não vale para essas partes. Os detalhes estão em [NOTICE.md](NOTICE.md).
