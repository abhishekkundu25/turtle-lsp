package io.github.abhishekkundu25.turtlelsp;

import com.intellij.execution.configurations.GeneralCommandLine;
import com.intellij.openapi.application.PathManager;
import com.intellij.openapi.project.Project;
import com.redhat.devtools.lsp4ij.LanguageServerFactory;
import com.redhat.devtools.lsp4ij.client.features.LSPClientFeatures;
import com.redhat.devtools.lsp4ij.server.CannotStartProcessException;
import com.redhat.devtools.lsp4ij.server.OSProcessStreamConnectionProvider;
import com.redhat.devtools.lsp4ij.server.StreamConnectionProvider;
import java.io.File;
import java.nio.file.Path;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/** Starts turtle-lsp over stdio for LSP4IJ. */
public final class TurtleLanguageServerFactory implements LanguageServerFactory {
    public static final String SERVER_ID = "turtleLsp";

    @Override
    public @NotNull StreamConnectionProvider createConnectionProvider(@NotNull Project project) {
        return new Process(project);
    }

    @Override
    public @NotNull LSPClientFeatures createClientFeatures() {
        return new TurtleClientFeatures();
    }

    /**
     * The plugin's folder: the parent of the `lib` folder that holds its jar.
     * PluginManagerCore.getPlugin would say the same, but it is internal API.
     */
    static @Nullable Path pluginDir() {
        String jar = PathManager.getJarPathForClass(TurtleLanguageServerFactory.class);
        Path lib = jar == null ? null : Path.of(jar).getParent();
        return lib == null ? null : lib.getParent();
    }

    /** The binary this plugin bundles for this platform, if it has one. */
    static @Nullable Path bundled() {
        String platform = ServerLocator.platform(System.getProperty("os.name"), System.getProperty("os.arch"));
        Path plugin = pluginDir();
        if (platform == null || plugin == null) return null;
        return plugin
                .resolve("server")
                .resolve(platform)
                .resolve(ServerLocator.exe(System.getProperty("os.name")));
    }

    /** The binary to start. A plugin zip may lose the executable bit: only the plugin's own copy gets it back. */
    static File runnable(ServerLocator.Command c) {
        File exe = c.path().toFile();
        if (c.source() == ServerLocator.Source.BUNDLED && !exe.canExecute()) exe.setExecutable(true);
        return exe;
    }

    private static final class Process extends OSProcessStreamConnectionProvider {
        private final @Nullable String error;

        Process(Project project) {
            String os = System.getProperty("os.name");
            ServerLocator.Found found = ServerLocator.find(
                    TurtleLspSettings.getInstance().getState().serverPath,
                    bundled(),
                    System.getenv("PATH"),
                    ServerLocator.exe(os),
                    File.pathSeparator);
            if (found instanceof ServerLocator.Command c) {
                File exe = runnable(c);
                GeneralCommandLine line = new GeneralCommandLine(exe.getAbsolutePath());
                // The project's folder, when it is on disk: a working directory
                // that does not exist stops the process from starting.
                String base = project.getBasePath();
                if (base != null && new File(base).isDirectory()) line.withWorkDirectory(base);
                setCommandLine(line);
                error = null;
            } else {
                error = ((ServerLocator.Error) found).message();
            }
        }

        @Override
        public void start() throws CannotStartProcessException {
            if (error != null) throw new CannotStartProcessException(error);
            super.start();
        }
    }
}
