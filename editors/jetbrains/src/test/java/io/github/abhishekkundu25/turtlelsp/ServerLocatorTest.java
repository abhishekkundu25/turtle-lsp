package io.github.abhishekkundu25.turtlelsp;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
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

    @Test
    public void platformsAreNamedAsTheReleaseNamesThem() {
        assertEquals("darwin-arm64", ServerLocator.platform("Mac OS X", "aarch64"));
        assertEquals("darwin-x64", ServerLocator.platform("Mac OS X", "x86_64"));
        assertEquals("linux-x64", ServerLocator.platform("Linux", "amd64"));
        assertEquals("linux-arm64", ServerLocator.platform("Linux", "aarch64"));
        assertEquals("win32-x64", ServerLocator.platform("Windows 11", "amd64"));
        assertEquals("win32-arm64", ServerLocator.platform("Windows 11", "aarch64"));
        assertNull(ServerLocator.platform("FreeBSD", "amd64"));
        assertNull(ServerLocator.platform("Linux", "riscv64"));
        assertEquals("turtle-lsp.exe", ServerLocator.exe("Windows 11"));
        assertEquals("turtle-lsp", ServerLocator.exe("Linux"));
    }
}
