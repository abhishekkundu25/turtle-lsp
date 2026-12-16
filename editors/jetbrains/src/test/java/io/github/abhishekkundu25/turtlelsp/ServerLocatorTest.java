package io.github.abhishekkundu25.turtlelsp;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.File;
import java.io.IOException;
import java.nio.file.FileSystems;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import org.junit.Assume;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

public class ServerLocatorTest {
    @Rule
    public TemporaryFolder tmp = new TemporaryFolder();

    /** The binary's name here, and PATH's separator: as the plugin passes them. */
    private static final String EXE = ServerLocator.exe(System.getProperty("os.name"));
    private static final String SEP = File.pathSeparator;

    /**
     * Whether a file can lack the right to run. On Windows every file can run,
     * as far as Java sees it: there a file "that cannot run" is one without
     * the binary's name ({@code turtle-lsp}, no {@code .exe}), which PATH
     * lookup skips and a configured path takes as it is.
     */
    private static final boolean POSIX = FileSystems.getDefault().supportedFileAttributeViews().contains("posix");

    /** An executable file with the binary's name in {@code dir}. */
    private Path exe(String dir) throws IOException {
        Path f = file(dir, EXE);
        assertTrue(f.toFile().setExecutable(true));
        return f;
    }

    /** A file named turtle-lsp in {@code dir} that cannot run. */
    private Path plain(String dir) throws IOException {
        return file(dir, "turtle-lsp");
    }

    private Path file(String dir, String name) throws IOException {
        Path d = tmp.getRoot().toPath().resolve(dir);
        Files.createDirectories(d);
        return Files.createFile(d.resolve(name));
    }

    private static ServerLocator.Found find(String configured, Path bundled, String path) {
        return ServerLocator.find(configured, bundled, path, EXE, SEP);
    }

    @Test
    public void aConfiguredPathIsUsedAsItIs() throws IOException {
        Path set = exe("set");
        Path bundled = exe("bundled");
        assertEquals(new ServerLocator.Command(set, ServerLocator.Source.CONFIGURED), find(set.toString(), bundled, null));
    }

    @Test
    public void aConfiguredPathThatIsMissingOrRelativeIsAnErrorNotAFallBack() throws IOException {
        Path bundled = exe("bundled");
        String missing = tmp.getRoot().toPath().resolve("nope/turtle-lsp").toString();
        var e = find(missing, bundled, null);
        assertTrue(e instanceof ServerLocator.Error err && err.message().contains("does not exist"));
        var r = find("bin/turtle-lsp", bundled, null);
        assertTrue(r instanceof ServerLocator.Error err && err.message().contains("absolute"));
    }

    @Test
    public void aMalformedPathEntryIsSkippedAndAMalformedConfiguredPathIsAnError() throws IOException {
        Path onPath = exe("path");
        // A NUL is malformed on every system (a quote is too, on Windows).
        assertEquals(new ServerLocator.Command(onPath, ServerLocator.Source.PATH), find(null, null, "/bad\0dir" + SEP + onPath.getParent()));
        var e = find("/bad\0dir/turtle-lsp", null, onPath.getParent().toString());
        assertTrue(String.valueOf(e), e instanceof ServerLocator.Error err && err.message().contains("/bad"));
    }

    /**
     * Every configured path, bundled binary and {@code PATH}: one answer, the
     * one written here, and only the bundled binary is made executable.
     */
    @Test
    public void everySourceOrderAndFileStateGivesOneAnswerAndChangesNoUserFile() throws IOException {
        Path root = tmp.getRoot().toPath();
        Path good = exe("user/good");
        Path notExe = plain("user/plain");
        Path pathGood = exe("path/good");
        Path pathPlain = plain("path/plain");
        Path bundled = plain("plugin/server");
        Map<String, String> configured = new java.util.LinkedHashMap<>();
        configured.put("unset", null);
        configured.put("good", good.toString());
        configured.put("missing", root.resolve("nope/turtle-lsp").toString());
        configured.put("relative", "bin/turtle-lsp");
        configured.put("not executable", notExe.toString());
        configured.put("malformed", root + "/bad\0name");
        // What a configured path gives, whatever the other two are.
        Map<String, String> ownAnswer = Map.of(
                "good", "CONFIGURED " + good,
                "missing", "error: does not exist",
                "relative", "error: must be absolute",
                "not executable", POSIX ? "error: is not executable" : "CONFIGURED " + notExe,
                "malformed", "error: is not a valid path");
        Map<String, String> paths = new java.util.LinkedHashMap<>();
        paths.put("empty", "");
        paths.put("malformed entry", root + "/bad\0dir");
        paths.put("not executable", pathPlain.getParent().toString());
        paths.put("good", pathGood.getParent().toString());
        // With no configured path: by hand, for each bundled and PATH.
        Map<String, String> unset = Map.of(
                "present empty", "BUNDLED " + bundled,
                "present malformed entry", "BUNDLED " + bundled,
                "present not executable", "BUNDLED " + bundled,
                "present good", "BUNDLED " + bundled,
                "absent empty", "error: not found",
                "absent malformed entry", "error: not found",
                "absent not executable", "error: not found",
                "absent good", "PATH " + pathGood);
        for (var c : configured.entrySet()) {
            for (boolean present : new boolean[] {true, false}) {
                for (var p : paths.entrySet()) {
                    String row = c.getKey() + " / bundled " + (present ? "present" : "absent") + " / PATH " + p.getKey();
                    String want = c.getValue() == null
                            ? unset.get((present ? "present " : "absent ") + p.getKey())
                            : ownAnswer.get(c.getKey());
                    // A PATH entry in the middle, between a malformed one and the end.
                    String path = root + "/bad\0first" + SEP + p.getValue();
                    var found = find(c.getValue(), present ? bundled : root.resolve("plugin/none/turtle-lsp"), path);
                    String got = switch (found) {
                        case ServerLocator.Command cmd -> cmd.source() + " " + cmd.path();
                        case ServerLocator.Error err -> "error: " + err.message();
                    };
                    assertTrue(row + ": " + got + ", expected " + want, want.startsWith("error: ")
                            ? got.startsWith("error: ") && got.contains(want.substring(7)) : got.equals(want));
                    if (found instanceof ServerLocator.Command cmd) TurtleLanguageServerFactory.runnable(cmd);
                    assertTrue(row, Files.isExecutable(good) && Files.isExecutable(pathGood));
                    if (!POSIX) continue;
                    assertFalse(row, Files.isExecutable(notExe) || Files.isExecutable(pathPlain));
                    if (!bundled.toFile().setExecutable(false)) throw new IOException("chmod " + bundled);
                }
            }
        }
    }

    @Test
    public void onWindowsTheBundledAndPathBinariesEndInExe() throws IOException {
        String os = System.getProperty("os.name");
        Assume.assumeTrue("Windows only (this is " + os + ")", os.toLowerCase(java.util.Locale.ROOT).startsWith("windows"));
        assertEquals("turtle-lsp.exe", ServerLocator.exe(os));
        Path bundled = TurtleLanguageServerFactory.bundled();
        assertTrue(String.valueOf(bundled), bundled != null && bundled.getFileName().toString().equals("turtle-lsp.exe"));
        // A quote makes a PATH entry malformed on Windows: it is skipped.
        Path dir = Files.createDirectories(tmp.getRoot().toPath().resolve("path"));
        Path onPath = Files.createFile(dir.resolve("turtle-lsp.exe"));
        assertEquals(new ServerLocator.Command(onPath, ServerLocator.Source.PATH),
                ServerLocator.find(null, null, "C:\\bad\"dir;" + dir, "turtle-lsp.exe", ";"));
    }

    @Test
    public void theBundledBinaryComesBeforeThePath() throws IOException {
        Path bundled = exe("bundled");
        Path onPath = exe("path");
        assertEquals(new ServerLocator.Command(bundled, ServerLocator.Source.BUNDLED), find("  ", bundled, onPath.getParent().toString()));
    }

    @Test
    public void aFileOnThePathThatCannotRunIsSkippedAndNeverMadeExecutable() throws IOException {
        Path broken = plain("first");
        Path good = exe("second");
        var found = find(null, null, broken.getParent() + SEP + good.getParent());
        assertEquals(new ServerLocator.Command(good, ServerLocator.Source.PATH), found);
        TurtleLanguageServerFactory.runnable((ServerLocator.Command) found);
        assertFalse("the PATH file was made executable", POSIX && Files.isExecutable(broken));
    }

    /** On Windows the configured path is taken as it is: the start reports a file that does not run. */
    @Test
    public void aConfiguredPathThatCannotRunIsAnError() throws IOException {
        Path set = plain("set");
        var e = find(set.toString(), exe("bundled"), null);
        if (!POSIX) {
            assertEquals(new ServerLocator.Command(set, ServerLocator.Source.CONFIGURED), e);
            return;
        }
        assertTrue(String.valueOf(e), e instanceof ServerLocator.Error err
                && err.message().contains("not executable") && err.message().contains(set.toString()));
        assertFalse(Files.isExecutable(set));
    }

    @Test
    public void onlyAbsolutePathEntriesCount() throws IOException {
        Path onPath = exe("path");
        String path = SEP + "relative/dir" + SEP + onPath.getParent();
        assertEquals(new ServerLocator.Command(onPath, ServerLocator.Source.PATH), find(null, tmp.getRoot().toPath().resolve("none"), path));
        assertTrue(find(null, null, SEP + "relative") instanceof ServerLocator.Error);
    }

    /**
     * Every archive target of test/fixtures/release-targets.json (the Gradle
     * test task passes its path), for every name of its architecture: the
     * folder and the binary name are the release's.
     */
    @Test
    public void platformsAreNamedAsTheReleaseNamesThem() throws IOException {
        JsonObject fixture = JsonParser.parseString(
                Files.readString(Path.of(System.getProperty("turtle.lsp.release.targets")))).getAsJsonObject();
        Map<String, String> osNames = Map.of("darwin", "Mac OS X", "linux", "Linux", "win32", "Windows 11");
        for (JsonElement e : fixture.getAsJsonArray("archives")) {
            JsonObject t = e.getAsJsonObject();
            String osName = osNames.get(t.get("os").getAsString());
            for (JsonElement arch : fixture.getAsJsonObject("architectures").getAsJsonArray(t.get("arch").getAsString())) {
                assertEquals(osName + " " + arch, t.get("target").getAsString(), ServerLocator.platform(osName, arch.getAsString()));
            }
            assertEquals(t.get("binary").getAsString(), ServerLocator.exe(osName));
        }
        assertNull(ServerLocator.platform("FreeBSD", "amd64"));
        assertNull(ServerLocator.platform("Linux", "riscv64"));
    }
}
