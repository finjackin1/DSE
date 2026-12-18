using System.Diagnostics;
using System.Net.Http;
using System.ServiceProcess;
using DSE.Core.HidHide;

namespace DSE.Core.Setup;

public enum DependencyStatus
{
    NotChecked,
    Installed,
    Missing
}

public sealed class DependencyState
{
    public required string Name { get; init; }
    public required string InstallerUrl { get; init; }   // download direto (auto)
    public required string DownloadPageUrl { get; init; } // página oficial (fallback manual)
    public DependencyStatus Status { get; set; } = DependencyStatus.NotChecked;
}

/// <summary>
/// Verificador + instalador de dependências. Roda a CADA execução: se
/// ViGEmBus e HidHide estiverem instalados, o app inicia normal; se faltar
/// algum, o assistente aparece.
///
/// Modelo HÍBRIDO de instalação: tenta baixar e abrir o instalador oficial
/// automaticamente (URLs fixas das versões atuais); se qualquer coisa
/// falhar (sem internet, antivírus, SmartScreen), o assistente oferece o
/// botão de download manual da página oficial como plano B.
/// </summary>
public sealed class DependencyInstaller
{
    // URLs fixas das versões atuais (releases oficiais da Nefarius).
    private const string ViGEmBusInstallerUrl =
        "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe";
    private const string ViGEmBusDownloadPage = "https://github.com/nefarius/ViGEmBus/releases/latest";

    private const string HidHideInstallerUrl =
        "https://github.com/nefarius/HidHide/releases/download/v1.5.230.0/HidHide_1.5.230_x64.exe";
    private const string HidHideDownloadPage = "https://github.com/nefarius/HidHide/releases/latest";

    public DependencyState ViGEmBusState { get; } = new()
    {
        Name = "ViGEmBus Driver",
        InstallerUrl = ViGEmBusInstallerUrl,
        DownloadPageUrl = ViGEmBusDownloadPage
    };

    public DependencyState HidHideState { get; } = new()
    {
        Name = "HidHide Driver",
        InstallerUrl = HidHideInstallerUrl,
        DownloadPageUrl = HidHideDownloadPage
    };

    /// <summary>Verifica os dois drivers. Retorna true se TODOS instalados.</summary>
    public bool CheckAll()
    {
        CheckViGEmBus();
        CheckHidHide();
        return ViGEmBusState.Status == DependencyStatus.Installed
            && HidHideState.Status == DependencyStatus.Installed;
    }

    public IEnumerable<DependencyState> GetMissing()
    {
        if (ViGEmBusState.Status == DependencyStatus.Missing) yield return ViGEmBusState;
        if (HidHideState.Status == DependencyStatus.Missing) yield return HidHideState;
    }

    /// <summary>
    /// Baixa o instalador da dependência e o executa (o usuário passa pelo
    /// UAC e pela UI do instalador oficial). Retorna true se conseguiu ao
    /// menos INICIAR o instalador; false se o download/execução falhou (aí o
    /// assistente cai no download manual).
    /// </summary>
    public async Task<bool> TryDownloadAndRunInstallerAsync(DependencyState dep)
    {
        var r = await InstallAsync(dep);
        return r.Started;
    }

    public sealed record InstallResult(bool Started, int ExitCode, bool NowInstalled);

    /// <summary>
    /// Baixa, abre o instalador oficial, ESPERA ele fechar e confere de novo se a
    /// dependência apareceu. Started=false → download/execução falhou (plano B manual).
    /// ExitCode 3010 / 1641 = instalou mas pede reinício; 1602/1223 = cancelou.
    /// </summary>
    public async Task<InstallResult> InstallAsync(DependencyState dep)
    {
        string? tempPath = null;
        try
        {
            tempPath = Path.Combine(Path.GetTempPath(),
                $"DSE_{dep.Name.Replace(" ", "")}_{Guid.NewGuid():N}.exe");

            using (var http = new HttpClient())
            {
                http.Timeout = TimeSpan.FromMinutes(3);
                http.DefaultRequestHeaders.UserAgent.ParseAdd("DSE-Setup");
                using var resp = await http.GetAsync(dep.InstallerUrl);
                resp.EnsureSuccessStatusCode();
                var bytes = await resp.Content.ReadAsByteArrayAsync();
                if (bytes.Length < 100_000) throw new InvalidDataException("download incompleto");
                await File.WriteAllBytesAsync(tempPath, bytes);
            }

            // UseShellExecute=true deixa o Windows lidar com o prompt de
            // elevação (UAC) do instalador assinado.
            using var proc = Process.Start(new ProcessStartInfo
            {
                FileName = tempPath,
                UseShellExecute = true
            });
            if (proc == null) return new InstallResult(false, -1, false);

            await proc.WaitForExitAsync();
            int code = proc.ExitCode;

            // Dá um tempo pro serviço/driver registrar e confere de verdade.
            bool ok = false;
            for (int i = 0; i < 6 && !ok; i++)
            {
                if (i > 0) await Task.Delay(1000);
                ok = IsInstalledNow(dep);
            }
            return new InstallResult(true, code, ok);
        }
        catch
        {
            // Qualquer falha (download, antivírus, execução, UAC negado) -> plano B manual.
            return new InstallResult(false, -1, false);
        }
        finally
        {
            try { if (tempPath != null && File.Exists(tempPath)) File.Delete(tempPath); } catch { /* ainda em uso */ }
        }
    }

    /// <summary>Confere UMA dependência agora e atualiza o estado dela.</summary>
    public bool IsInstalledNow(DependencyState dep)
    {
        if (ReferenceEquals(dep, ViGEmBusState)) CheckViGEmBus();
        else if (ReferenceEquals(dep, HidHideState)) CheckHidHide();
        return dep.Status == DependencyStatus.Installed;
    }

    private void CheckViGEmBus()
    {
        try
        {
            using var sc = new ServiceController("ViGEmBus");
            var _ = sc.Status;
            ViGEmBusState.Status = DependencyStatus.Installed;
        }
        catch
        {
            ViGEmBusState.Status = DependencyStatus.Missing;
        }
    }

    private void CheckHidHide()
    {
        try
        {
            var hidHide = new HidHideService();
            HidHideState.Status = hidHide.IsAvailable ? DependencyStatus.Installed : DependencyStatus.Missing;
        }
        catch
        {
            HidHideState.Status = DependencyStatus.Missing;
        }
    }
}
