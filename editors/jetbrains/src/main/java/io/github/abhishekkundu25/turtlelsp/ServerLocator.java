package io.github.abhishekkundu25.turtlelsp;

import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.Path;
import java.util.Locale;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * Which turtle-lsp binary to run: the path in the settings, as it is, or
 * reported when it is malformed, relative, missing or not executable (never
 * replaced by another binary); otherwise the one the plugin bundles for this
 * platform, then the first absolute {@code PATH} entry that holds an
 * executable one. A relative or empty {@code PATH} entry means the working
 * directory, which is the project, so it is never used; a malformed one is
 * skipped. The answer says where the binary came from: only the bundled one
 * is the plugin's to make executable.
 */
final class ServerLocator {
    static final String NOT_FOUND =
            "turtle-lsp binary not found. Set its path in Settings | Tools | turtle-lsp, or put turtle-lsp on the PATH.";

    /** The binary to run, or why there is none. */
    sealed interface Found permits Command, Error {}

    enum Source { CONFIGURED, BUNDLED, PATH }

    record Command(@NotNull Path path, @NotNull Source source) implements Found {}

    record Error(@NotNull String message) implements Found {}

    private ServerLocator() {}

    static @NotNull Found find(
            @Nullable String configured,
            @Nullable Path bundled,
            @Nullable String pathEnv,
            @NotNull String exe,
            @NotNull String pathSeparator) {
        String set = configured == null ? "" : configured.trim();
        if (!set.isEmpty()) {
            Path p = path(set);
            if (p == null) {
                return new Error("The turtle-lsp path is not a valid path: " + set);
            }
            if (!p.isAbsolute()) {
                return new Error("The turtle-lsp path must be absolute, not \"" + set + "\".");
            }
            if (!Files.isRegularFile(p)) {
                return new Error("The turtle-lsp path does not exist: " + set);
            }
            if (!Files.isExecutable(p)) {
                return new Error("The turtle-lsp path is not executable: " + set);
            }
            return new Command(p, Source.CONFIGURED);
        }
        if (bundled != null && Files.isRegularFile(bundled)) {
            return new Command(bundled, Source.BUNDLED);
        }
        if (pathEnv != null) {
            for (String dir : pathEnv.split(java.util.regex.Pattern.quote(pathSeparator))) {
                Path d = path(dir);
                if (d == null || dir.isEmpty() || !d.isAbsolute()) continue;
                Path candidate = d.resolve(exe);
                if (Files.isRegularFile(candidate) && Files.isExecutable(candidate)) {
                    return new Command(candidate, Source.PATH);
                }
            }
        }
        return new Error(NOT_FOUND);
    }

    /** {@code s} as a path, or {@code null} when it cannot be one (a NUL; a quote on Windows). */
    private static @Nullable Path path(String s) {
        try {
            return Path.of(s);
        } catch (InvalidPathException e) {
            return null;
        }
    }

    /**
     * The folder the release puts this platform's binary in, as the VS Code
     * targets name them ({@code darwin-arm64}, {@code win32-x64}, ...), or
     * {@code null} for a platform with no binary.
     */
    static @Nullable String platform(@NotNull String osName, @NotNull String osArch) {
        String os = osName.toLowerCase(Locale.ROOT);
        String arch = osArch.toLowerCase(Locale.ROOT);
        String a = switch (arch) {
            case "aarch64", "arm64" -> "arm64";
            case "amd64", "x86_64" -> "x64";
            default -> null;
        };
        if (a == null) return null;
        if (os.startsWith("mac") || os.startsWith("darwin")) return "darwin-" + a;
        if (os.startsWith("windows")) return "win32-" + a;
        if (os.startsWith("linux")) return "linux-" + a;
        return null;
    }

    static @NotNull String exe(@NotNull String osName) {
        return osName.toLowerCase(Locale.ROOT).startsWith("windows") ? "turtle-lsp.exe" : "turtle-lsp";
    }
}
