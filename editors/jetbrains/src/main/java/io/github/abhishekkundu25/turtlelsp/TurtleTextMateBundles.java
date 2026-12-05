package io.github.abhishekkundu25.turtlelsp;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.plugins.textmate.api.TextMateBundleProvider;

/**
 * The grammars of the VS Code extension, as a TextMate bundle: they give the
 * file types and their colours before the server's semantic tokens arrive.
 */
public final class TurtleTextMateBundles implements TextMateBundleProvider {
    @Override
    public @NotNull List<PluginBundle> getBundles() {
        Path plugin = TurtleLanguageServerFactory.pluginDir();
        if (plugin == null) return List.of();
        Path dir = plugin.resolve("textmate").resolve("turtle-lsp");
        return Files.isDirectory(dir) ? List.of(new PluginBundle("turtle-lsp", dir)) : List.of();
    }
}
