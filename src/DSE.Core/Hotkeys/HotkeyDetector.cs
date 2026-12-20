using DSE.Core.Virtual;

namespace DSE.Core.Hotkeys;

public enum HotkeyEvent
{
    SetProfilePs,       // Share segurado por 1s → perfil DualShock 4
    SetProfileXbox,     // Options segurado por 1s → perfil Xbox 360
    ToggleEmulation,    // PS segurado 1s–3s e SOLTO → liga/desliga a emulação
    PowerOffController, // PS segurado por 3s → desliga o controle
    ToggleLedMode,      // Clique no touchpad + PS segurados por 1s
    PsHoldCue           // PS chegou em 1s: "pode soltar pra alternar a emulação" (só retorno tátil)
}

/// <summary>
/// Detecta atalhos de botões físicos a partir do stream contínuo de
/// NormalizedInputState. Mantém estado interno (timers, flags de "já disparado")
/// para evitar disparo repetido enquanto os botões continuam pressionados.
///
/// Atalhos:
///  - Share segurado 1s  → perfil PS (DualShock 4). Já estando nele, nada muda.
///  - Options segurado 1s → perfil Xbox 360. Mesma regra.
///  - PS segurado, decidido no SOLTAR:
///      solto entre 1s e 3s → liga/desliga a emulação;
///      segurado até 3s     → desliga o controle (dispara no instante dos 3s).
///    Quem só quer desligar não mexe na emulação (ela só muda ao soltar), e
///    quem quer alternar a emulação solta ao sentir a vibração dos 1s.
///  - Touchpad + PS por 1s → modo da luz.
///
/// Share/Options junto com o PS cancelam as ações do PS (o PS + Share é o
/// pareamento do controle; nada do DSE deve disparar no meio disso).
/// </summary>
public sealed class HotkeyDetector
{
    private const int HoldMs = 1000;
    private const int PowerOffMs = 3000;

    // Começa TRAVADO: o atalho de alternar emulação DESTRÓI a sessão e cria
    // outra (ou o monitor), e cada uma nasce com um detector novo. Um detector
    // novo só passa a valer depois de ver PS, Share e Options soltos pelo menos
    // uma vez — senão contaria de novo uma segurada herdada do anterior e viraria
    // cascata (desativa, ativa, desativa...). Não basta checar o primeiro estado:
    // aquele report podia chegar com o botão momentaneamente solto.
    private bool _aguardandoSoltar = true;

    private DateTime? _shareInicio;
    private bool _shareDisparou;
    private DateTime? _optionsInicio;
    private bool _optionsDisparou;

    private DateTime? _psInicio;
    private bool _psCueDisparou;
    private bool _psDesligou;
    private bool _psLuzDisparou;
    private bool _psCancelado;   // Share/Options apertados durante a segurada
    private bool _psTouchpad;    // clique no touchpad durante a segurada

    public event Action<HotkeyEvent>? HotkeyTriggered;

    /// <summary>
    /// Deve ser chamado a cada novo estado lido do controle físico (mesmo loop
    /// que alimenta o VirtualController). Não bloqueia, apenas inspeciona o estado.
    /// </summary>
    public void Feed(NormalizedInputState state, DateTime timestampUtc)
    {
        if (_aguardandoSoltar)
        {
            if (!state.Ps && !state.Share && !state.Options) _aguardandoSoltar = false;
            ResetarTudo();
            return;
        }

        HandleProfileHolds(state, timestampUtc);
        HandlePs(state, timestampUtc);
    }

    private void ResetarTudo()
    {
        _shareInicio = _optionsInicio = _psInicio = null;
        _shareDisparou = _optionsDisparou = false;
        _psCueDisparou = _psDesligou = _psLuzDisparou = _psCancelado = _psTouchpad = false;
    }

    /// <summary>
    /// Share OU Options sozinhos (sem o outro e sem o PS) por 1s. Apertar os
    /// dois ao mesmo tempo, ou junto com o PS, não conta.
    /// </summary>
    private void HandleProfileHolds(NormalizedInputState s, DateTime now)
    {
        bool share = s.Share && !s.Options && !s.Ps;
        bool options = s.Options && !s.Share && !s.Ps;

        Segurar(share, ref _shareInicio, ref _shareDisparou, now, HotkeyEvent.SetProfilePs);
        Segurar(options, ref _optionsInicio, ref _optionsDisparou, now, HotkeyEvent.SetProfileXbox);
    }

    private void Segurar(bool pressionado, ref DateTime? inicio, ref bool disparou, DateTime now, HotkeyEvent evento)
    {
        if (!pressionado)
        {
            inicio = null;
            disparou = false;
            return;
        }

        inicio ??= now;
        if (!disparou && (now - inicio.Value).TotalMilliseconds >= HoldMs)
        {
            disparou = true;
            HotkeyTriggered?.Invoke(evento);
        }
    }

    private void HandlePs(NormalizedInputState s, DateTime now)
    {
        if (s.Ps)
        {
            _psInicio ??= now;

            // Qualquer Share/Options durante a segurada cancela o PS: é o
            // pareamento (PS + Share) ou um combo que não é nosso.
            if (s.Share || s.Options) _psCancelado = true;
            if (s.TouchpadClick) _psTouchpad = true;
            if (_psCancelado) return;

            double ms = (now - _psInicio.Value).TotalMilliseconds;

            if (_psTouchpad)
            {
                if (!_psLuzDisparou && ms >= HoldMs)
                {
                    _psLuzDisparou = true;
                    HotkeyTriggered?.Invoke(HotkeyEvent.ToggleLedMode);
                }
                return;
            }

            if (!_psCueDisparou && ms >= HoldMs)
            {
                _psCueDisparou = true;
                HotkeyTriggered?.Invoke(HotkeyEvent.PsHoldCue);
            }

            if (!_psDesligou && ms >= PowerOffMs)
            {
                _psDesligou = true;
                HotkeyTriggered?.Invoke(HotkeyEvent.PowerOffController);
            }
            return;
        }

        // PS solto: se foi uma segurada "limpa" de 1s a 3s, alterna a emulação.
        if (_psInicio != null && !_psCancelado && !_psTouchpad && !_psDesligou && !_psLuzDisparou)
        {
            double ms = (now - _psInicio.Value).TotalMilliseconds;
            if (ms >= HoldMs && ms < PowerOffMs)
                HotkeyTriggered?.Invoke(HotkeyEvent.ToggleEmulation);
        }

        _psInicio = null;
        _psCueDisparou = _psDesligou = _psLuzDisparou = _psCancelado = _psTouchpad = false;
    }
}
