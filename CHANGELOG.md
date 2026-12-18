# H-Unit Launcher

## 0.6.9 • 18/12/2026

- VODKA e VODKA RDNA iniciam com `LARP_SHADER_REPLACE` apontando para a pasta correta. Para RDNA, a instalação/update baixa os shaders oficiais pelo script do projeto e verifica os arquivos com o manifesto gerado a partir do SHA-256 do ZIP upstream.
- Ports RDNA já instalados mostram o estado dos shaders e oferecem **Corrigir shaders**. PowerShell 7 é detectado no Windows ou instalado como dependência portátil verificada, sem exigir privilégios de administrador.
- Port Victory Bogdy AMD: sincroniza metadados e hashes do catálogo oficial do autor, baixa e valida as partes do ZIP e o SHA-256 do arquivo remontado, e inicia pelo `PLAY_AMD.ps1` oficial. Se o PowerShell 7 não estiver instalado, o launcher baixa uma cópia portátil oficial verificada para a pasta do port, sem alterar o Windows nem exigir privilégios de administrador. O perfil pode apontar para tabelas BCPack externas que o usuário já possui; o launcher não as distribui.

## 0.6.8 • 16/12/2026

- Bench e Diagnóstico detectam RAM no limite: quando a memória livre do Windows cai abaixo do que a camada pede, ela pausa a pré-compilação de shaders e os shaders passam a ser compilados durante o jogo. O launcher mostra por quanto tempo a pré-compilação ficou pausada, quantas travadas foram compilação, o pior quadro e a menor RAM livre, e sugere quanto deixar livre e quando vale ir para 32 GB.
- Travadas de compilação de shader são separadas das de processador: antes eram contadas como espera pela tradução de listas, porque são as threads de tradução que compilam. O achado de processador passa a contar só as esperas sem compilação.
- Nos gráficos do Bench, as travadas de compilação aparecem em azul, e o card Log da camada ganha as linhas de compilação e de pré-compilação pausada.

## 0.6.7 • 16/12/2026

- Jogo vinculado a um componente que saiu do catálogo (Larp AMD e MiniXS saíram na versão 8): o Jogar diz qual era e manda escolher outro em Mais seções > Configurações gráficas, em vez de "Componente fora do catálogo autorizado". O seletor mostra o componente antigo marcado como fora do catálogo, em vez de aparentar "Sem componente". O painel lateral também avisa e ganha o botão Trocar componente.
- Configurações gráficas aparece no menu, em Mais seções.
- Importar arquivo: a recusa diz o que foi escolhido. Se for o pacote de outro port, indica a página certa. Se for um instalador .exe, explica que não é o pacote. Se nenhuma versão bater, lista os arquivos e as versões aceitas. O diálogo só oferece o formato que cada port publica, então o instalador do projeto não aparece mais como opção.

## 0.6.6 • 16/12/2026 • Não publicada

- As mudanças desta versão saíram na 0.6.7.

## 0.6.5 • 16/12/2026

- Nova aba Bench na Biblioteca, ao lado de Ports e Jogos: cada sessão iniciada pelo launcher grava o consumo segundo a segundo (CPU do PC e do jogo, GPU, VRAM, RAM, FPS do PresentMon, clocks, temperatura e energia da GPU) e o que a camada registrou sobre travadas, tempo de quadro e memória da placa. Os gráficos mostram a sessão inteira com as travadas marcadas.
- Exportar pacote: um .zip por sessão com resumo, consumo.csv, sessao.json, o log completo da camada e as linhas de erro, sem o nome do usuário do Windows, para enviar à equipe. Copiar resumo põe o texto pronto para colar. Nada é enviado automaticamente.
- Diagnóstico de gargalo: quando a camada fica esperando as threads que traduzem as listas de comandos da GPU durante o jogo, o launcher avisa que o processador está no limite e que o carregamento do mapa chega atrasado (chão, ruas e objetos aparecendo tarde ou sumindo). Comum em processadores de 6 núcleos. No VODKA, sugere LARP_THIN_THREADS=2 e, se continuar, LARP_DEFER_LISTS=0, nas variáveis de ambiente do perfil.
- Memória de vídeo no limite: os resumos de memória da camada separam falta de VRAM de falta de processador.
- A página Diagnóstico mostra os achados da última sessão e leva direto ao Bench.

## 0.6.4 • 16/12/2026

- Menu lateral organizado por Jogar, Configurar e Sistema, com nova aba Mods e referências aos projetos comunitários do PortWatch.
- A atualização automática também atende ports cujo catálogo só disponibiliza pré-lançamentos; os binários continuam verificados pelo SHA-256 do catálogo assinado.
- Catálogo v10 sincroniza releases do GitHub, LarpCity e Sixmoon 5 sem credenciais. Valida manifestos oficiais do LarpCity e calcula SHA-256 dos ZIPs do Sixmoon durante o download para validar a distribuição assinada.
- Referências de mods são adicionadas localmente e abertas no GitHub do autor. O launcher não baixa nem injeta código de terceiros.

## 0.6.3 • 16/12/2026

- Catálogo local v8 removeu MiniXS e Larp AMD indisponíveis. LarpCity migrou ao forge próprio, com estável e RC verificadas no checksum do autor.
- Sixmoon portátil e canal clássico, e OldWolf RX 580 foram adicionados e instalados numa pasta temporária para validação.
- VIctory-Turing permite vincular uma compilação NVIDIA local por SHA-256.
- Orientador ajustado para GPUs potentes, respostas antigas da IA e parâmetros compatíveis com cada runtime.
- Saves reorganizados, com criação e restauração desativadas enquanto o jogo está aberto.
- Janela inicial e captura de GPU melhoradas.

## 0.6.2 • 14/12/2026

- Console: a saída completa da camada aparece no launcher em tempo real, com filtro de erros e avisos, busca e um arquivo de log por sessão (as 30 últimas ficam guardadas). A camada não abre mais uma janela de console própria.
- Análise do fechamento: o código de saída, o crashes.log da camada e as linhas do log são comparados com os casos documentados pelo LarpCity e pelo Clancy, e o launcher mostra o que aconteceu, a causa, como corrigir e as linhas que levaram a isso. Nos casos de arquivo faltando, a pasta do jogo é conferida na hora.
- Copiar relatório: o log da sessão com a análise, pronto para colar, sem o nome do usuário do Windows.

## 0.6.1 • 14/12/2026

- Nova camada: Clancy (ka1qux/clancy-larp), baseado no larp-amd. O launcher instala, verifica, atualiza e inicia o Clancy com as variáveis CLANCY_* e grava os ajustes documentados no settings.ini dele, incluindo DLSS Ray Reconstruction, densidade de pessoas e trânsito e o MVFG até 6x.
- O orçamento de streaming só é repassado ao Clancy entre 2000 e 16000 MB, como o projeto documenta.
- Um catálogo com uma camada que esta versão não conhece deixa só essa camada de fora, em vez de ser recusado inteiro.
- A sincronização agendada do catálogo passa a subir a versão acima da que vai embutida no launcher quando chega um release novo, para os clientes não ignorarem a atualização.

## 0.6.0 • 14/12/2026

- Primeiros passos: a camada recomendada para o seu hardware, a pasta da build do jogo (o executável é achado pelo MicrosoftGame.config) e Aplicar e jogar, que vincula a camada e aplica a configuração recomendada.
- Atualização automática do launcher ao abrir e das camadas ativas ao abrir e a cada 6 horas, com a versão anterior guardada para rollback. As duas podem ser desligadas em Configurações.
- O catálogo assinado passa a acompanhar sozinho os releases estáveis dos autores, a cada 6 horas.
- Todos os ajustes documentados por camada, em grupos: Series S ou X, orçamento, resolução, janela, HDR, nitidez, Frame Generation até 6x, Reflex com Boost, AMD Anti-Lag, qualidade, sombras com ray tracing, BVH, Ray Reconstruction e efeitos. "Padrão do jogo" devolve cada ajuste ao menu do jogo.

## 0.5.1 • 14/12/2026

- Análise por IA ligada: o launcher consulta o proxy no Cloudflare (Claude Haiku 5.5) uma única vez por PC e guarda a resposta. Sem internet ou sem o proxy, continua valendo a recomendação local.
- O proxy recusa credenciais ausentes ou malformadas antes de ler o pedido.
- Catálogo remoto assinado (versão 4) publicado e anexado ao release.

## 0.5.0 • 14/12/2026

- Novo visual: tema escuro tático com bordas de 1 px, sem gradientes, fonte monoespaçada para dados técnicos e ícones Lucide em toda a interface.
- Layout responsivo: sidebar agrupada, inspetor lateral com GPU, VRAM, CPU, RAM, runtime ativo, última sessão e recomendação; aproveitamento total da largura de 1080p a ultrawide e modo compacto com sidebar de ícones.
- Análise por IA limitada a uma por PC, vinculada a um identificador de hardware anônimo; reinstalar devolve a mesma análise sem nova consulta.
- README reescrito; documentos internos fora do repositório público.

## 0.4.0 • 14/12/2026 • Validação local

- Gerenciador de componentes para VODKA, VODKA RDNA, LarpCity (NVIDIA, AMD e Arc), Larp AMD e MiniXS: download do GitHub Releases com SHA-256, extração com hash por arquivo, versões lado a lado, rollback, verificação de integridade, importação local e histórico.
- Dependências fixadas por hash (Agility SDK 1.620.2, FSR 2.4.0, DLSS 310.9.16, XeSS 3.0.2, SDL3 3.4.20) instaladas junto ao componente.
- Compatibilidade medida pelo runtime D3D12: Shader Model, binding tier, enhanced barriers, waves de 32, mesh shaders, DXR, x86-64-v3, máquina virtual e nuvem.
- Configurações gráficas por jogo e perfil: adaptadores que gravam só chaves documentadas no settings.ini de cada camada, com cópia anterior, conferência e restauração. Dados e cache isolados por componente.
- Biblioteca de presets com perfis de 4 a 64 GB de VRAM, recomendação local e análise por IA com esquema v3.
- Proxy com token por instalação (prova de trabalho e HMAC), cotas por token, por IP e globais.
- Otimizador com estado atual, alteração proposta, benefício e efeitos colaterais; análise de processos em segundo plano.
- Diagnóstico de códigos de saída documentados pelas camadas, relatório técnico sem dados pessoais, clock efetivo da CPU e sensores NVIDIA.
- Interface em inglês (parcial) e correção da escolha do adaptador quando o DXGI lista a mesma GPU duas vezes.
- Pipeline de release com Authenticode dentro do bundler (certificado no runner ou SignPath) e assinatura do atualizador sobre o instalador final.

## 0.3.0 • 13/12/2026 • Validação local

- Instalação e alternância entre PresentMon 2.6.0 e 2.6.1 com SHA-256 e monitoramento opcional por processo.
- Busca de pastas de saves, filtros, autoria, licença, versão e compatibilidade por hash para saves do catálogo.
- Informações de Vulkan, memória e armazenamento, comparação de sessões e recomendações com alternativa e orçamento de VRAM.
- Verificação da versão assinada do atualizador, teste de contrato do proxy e atualização da dependência ZIP.

## 0.2.0 • 13/12/2026 • Validação local

- Identidade visual original, capas WebP, ícones de aplicativo e instalador em seis tamanhos.
- Registro e troca de builds locais com verificação SHA-256.
- Nove presets, modo Custom, cópias por perfil e reversão para DXVK.
- Catálogo de presets com verificação Ed25519 e cache opcional.
- Categorias de progresso, integridade dos backups, proteção de ZIP e exportação sem caminhos no manifesto.
- Análise com consentimento, cotas no proxy e fallback local.
- Exportação técnica JSON, confirmação de D3D12, pressão de memória e perfis do otimizador.
- Workflows para catálogo, Worker, testes e rascunho de release.
