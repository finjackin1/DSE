using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using DSE.Core.Controllers;
using DSE.Core.Setup;

namespace DSE.App.Views;

/// <summary>
/// Assistente de dependências faltantes. Só aparece quando o verificador
/// (a cada execução) encontra ViGEmBus ou HidHide faltando.
///
/// Modelo híbrido: o botão "Instalar" tenta baixar e rodar o instalador
/// oficial automaticamente. Se falhar (sem internet, antivírus), a linha
/// troca pra um botão "Baixar manualmente" que abre a página oficial.
/// Um botão geral "Já instalei — verificar de novo" revalida tudo.
/// </summary>
public partial class SetupWizardWindow : Window
{
    private readonly DependencyInstaller _installer;
    private readonly ControllerWatcher _watcher;

    public SetupWizardWindow(DependencyInstaller installer, ControllerWatcher watcher)
    {
        InitializeComponent();
        _installer = installer;
        _watcher = watcher;

        RenderMissing();
    }

    private readonly Dictionary<DependencyState, (Button Btn, TextBlock Status)> _linhas = new();

    private void RenderMissing()
    {
        DependencyList.Children.Clear();
        _linhas.Clear();
        foreach (var dep in _installer.GetMissing())
        {
            DependencyList.Children.Add(BuildDependencyRow(dep));
        }
    }

    private Border BuildDependencyRow(DependencyState dep)
    {
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var info = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        info.Children.Add(new TextBlock
        {
            Text = dep.Name,
            FontWeight = FontWeights.SemiBold,
            FontSize = 13,
            Foreground = (Brush)FindResource("TextBrush")
        });
        var statusText = new TextBlock
        {
            Text = "não instalado",
            FontSize = 11,
            Foreground = (Brush)FindResource("DisconnectedBrush")
        };
        info.Children.Add(statusText);
        Grid.SetColumn(info, 0);
        grid.Children.Add(info);

        var btn = new Button
        {
            Content = "Instalar",
            Style = (Style)FindResource("PrimaryButton"),
            VerticalAlignment = VerticalAlignment.Center,
            MinWidth = 130
        };
        _linhas[dep] = (btn, statusText);
        btn.Click += async (_, _) => await OnInstallClick(dep, btn, statusText);
        Grid.SetColumn(btn, 1);
        grid.Children.Add(btn);

        return new Border
        {
            Background = (Brush)FindResource("Surface2Brush"),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(14),
            Margin = new Thickness(0, 0, 0, 8),
            Child = grid
        };
    }

    private async Task OnInstallClick(DependencyState dep, Button btn, TextBlock statusText)
    {
        // Se já estamos em modo "manual" (tentativa automática falhou antes),
        // esse clique abre a página oficial em vez de tentar baixar de novo.
        if (btn.Tag as string == "manual")
        {
            OpenPage(dep.DownloadPageUrl);
            return;
        }

        await InstalarUma(dep, btn, statusText);
        FecharSeCompleto();
    }

    private bool _ocupado;

    /// <summary>Baixa, abre o instalador, espera ele terminar e confere sozinho.</summary>
    private async Task InstalarUma(DependencyState dep, Button btn, TextBlock statusText)
    {
        if (_ocupado) return;
        _ocupado = true;
        InstallAllButton.IsEnabled = false;
        RecheckButton.IsEnabled = false;
        btn.IsEnabled = false;
        btn.Content = "Baixando...";
        statusText.Text = "baixando o instalador oficial...";
        statusText.Foreground = (Brush)FindResource("AccentBrush");

        try
        {
            // O texto muda quando o instalador abre (o download termina antes disso).
            var tarefa = _installer.InstallAsync(dep);
            _ = Task.Delay(4000).ContinueWith(_ => Dispatcher.BeginInvoke(() =>
            {
                if (!tarefa.IsCompleted)
                {
                    btn.Content = "Instalando...";
                    statusText.Text = "conclua o instalador que abriu (aceite o pedido de administrador)";
                }
            }));
            var r = await tarefa;

            if (r.NowInstalled)
            {
                statusText.Text = r.ExitCode is 3010 or 1641
                    ? "instalado — REINICIE o PC para o Windows carregar o driver"
                    : "instalado ✓";
                statusText.Foreground = (Brush)FindResource("ConnectedBrush");
                btn.Content = "Instalado";
                btn.Tag = "ok";
            }
            else if (r.Started)
            {
                // Instalador abriu e fechou, mas o driver não apareceu: cancelou ou pede reinício.
                statusText.Text = r.ExitCode is 3010 or 1641
                    ? "instalado — REINICIE o PC e abra o DSE de novo"
                    : "não concluiu — tente de novo (ou reinicie o PC se o instalador pediu)";
                statusText.Foreground = (Brush)FindResource("DisconnectedBrush");
                btn.Content = "Tentar de novo";
                btn.IsEnabled = true;
            }
            else
            {
                // Plano B: próximo clique abre a página oficial (via Tag "manual").
                statusText.Text = "download automático falhou — baixe manualmente";
                statusText.Foreground = (Brush)FindResource("DisconnectedBrush");
                btn.Content = "Baixar manualmente";
                btn.Tag = "manual";
                btn.IsEnabled = true;
            }
        }
        finally
        {
            _ocupado = false;
            InstallAllButton.IsEnabled = true;
            RecheckButton.IsEnabled = true;
        }
    }

    private async void OnInstallAllClick(object sender, RoutedEventArgs e)
    {
        foreach (var dep in _installer.GetMissing().ToList())
        {
            if (!_linhas.TryGetValue(dep, out var l) || l.Btn.Tag as string == "ok") continue;
            await InstalarUma(dep, l.Btn, l.Status);
        }
        FecharSeCompleto();
    }

    /// <summary>Se tudo foi instalado, fecha: o App revalida e liga o monitor sozinho.</summary>
    private void FecharSeCompleto()
    {
        if (_installer.CheckAll()) Close();
    }

    private void OpenPage(string url)
    {
        try
        {
            Process.Start(new ProcessStartInfo { FileName = url, UseShellExecute = true });
        }
        catch
        {
            MessageBox.Show($"Não consegui abrir o navegador. Baixe manualmente em:\n\n{url}",
                "DSE", MessageBoxButton.OK, MessageBoxImage.Information);
        }
    }

    private void OnRecheckClick(object sender, RoutedEventArgs e)
    {
        if (_installer.CheckAll())
        {
            if (!_watcher.IsRunning)
                _watcher.Start();
            Close();
        }
        else
        {
            RenderMissing();
            MessageBox.Show("Ainda falta alguma dependência. Conclua a instalação e verifique de novo.",
                "DSE", MessageBoxButton.OK, MessageBoxImage.Warning);
        }
    }
}
