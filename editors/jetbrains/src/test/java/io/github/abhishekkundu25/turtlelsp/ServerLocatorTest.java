package io.github.abhishekkundu25.turtlelsp;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

public class ServerLocatorTest {
    @Rule
    public TemporaryFolder tmp = new TemporaryFolder();

    private Path exe(String dir) throws IOException {
        Path d = tmp.getRoot().toPath().resolve(dir);
        Files.createDirectories(d);
        return Files.createFile(d.resolve("turtle-lsp"));
    }

    private static ServerLocator.Found find(String configured, Path bundled, String path) {
        return ServerLocator.find(configured, bundled, path, "turtle-lsp", ":");
    }

    @Test
    public void aConfiguredPathIsUsedAsItIs() throws IOException {
        Path set = exe("set");
        Path bundled = exe("bundled");
        assertEquals(new ServerLocator.Command(set), find(set.toString(), bundled, null));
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
    public void theBundledBinaryComesBeforeThePath() throws IOException {
        Path bundled = exe("bundled");
        Path onPath = exe("path");
        assertEquals(new ServerLocator.Command(bundled), find("  ", bundled, onPath.getParent().toString()));
    }

    @Test
    public void onlyAbsolutePathEntriesCount() throws IOException {
        Path onPath = exe("path");
        String path = ":" + "relative/dir" + ":" + onPath.getParent();
        assertEquals(new ServerLocator.Command(onPath), find(null, tmp.getRoot().toPath().resolve("none"), path));
        assertTrue(find(null, null, ":relative") instanceof ServerLocator.Error);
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
