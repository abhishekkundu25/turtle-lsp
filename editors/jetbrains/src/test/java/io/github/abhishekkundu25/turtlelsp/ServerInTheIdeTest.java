package io.github.abhishekkundu25.turtlelsp;

import com.intellij.openapi.actionSystem.ActionManager;
import com.intellij.openapi.command.WriteCommandAction;
import com.intellij.psi.PsiFile;
import com.intellij.testFramework.PlatformTestUtil;
import com.intellij.testFramework.UsefulTestCase;
import com.intellij.testFramework.fixtures.CodeInsightTestFixture;
import com.intellij.testFramework.fixtures.IdeaProjectTestFixture;
import com.intellij.testFramework.fixtures.IdeaTestFixtureFactory;
import com.intellij.testFramework.fixtures.TestFixtureBuilder;
import com.intellij.testFramework.fixtures.impl.TempDirTestFixtureImpl;
import com.redhat.devtools.lsp4ij.LanguageServerItem;
import com.redhat.devtools.lsp4ij.LanguageServerWrapper;
import com.redhat.devtools.lsp4ij.LanguageServiceAccessor;
import com.redhat.devtools.lsp4ij.commands.editor.ShowReferencesAction;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Collection;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.function.Predicate;
import java.util.function.Supplier;
import org.eclipse.lsp4j.Diagnostic;
import org.eclipse.lsp4j.DiagnosticSeverity;
import org.jetbrains.plugins.textmate.TextMateService;

/**
 * The plugin in the IDE platform, with LSP4IJ and the server this repository
 * builds. The files are on disk; opening one starts turtle-lsp through the
 * plugin's factory and sends it the document, and the test reads the
 * diagnostics LSP4IJ receives for it.
 */
public class ServerInTheIdeTest extends UsefulTestCase {
    private CodeInsightTestFixture fixture;

    @Override
    protected void setUp() throws Exception {
        super.setUp();
        TestFixtureBuilder<IdeaProjectTestFixture> builder =
                IdeaTestFixtureFactory.getFixtureFactory().createFixtureBuilder(getName());
        fixture = IdeaTestFixtureFactory.getFixtureFactory()
                .createCodeInsightFixture(builder.getFixture(), new TempDirTestFixtureImpl());
        fixture.setUp();
        String server = System.getProperty("turtle.lsp.test.server");
        assertTrue("build the server first (cargo build --release): " + server, Files.isRegularFile(Path.of(server)));
        TurtleLspSettings.getInstance().getState().serverPath = server;
    }

    @Override
    protected void tearDown() throws Exception {
        try {
            TurtleLspSettings.getInstance().getState().serverPath = "";
            fixture.tearDown();
        } catch (Throwable e) {
            addSuppressedException(e);
        } finally {
            super.tearDown();
        }
    }

    /** Waits for `future` on the EDT without blocking it, at most 60 s. */
    private static <T> T await(CompletableFuture<T> future) {
        long end = System.nanoTime() + 60_000_000_000L;
        while (!future.isDone()) {
            assertTrue("no answer in 60 s", System.nanoTime() < end);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            sleep(50);
        }
        return future.join();
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            throw new RuntimeException(e);
        }
    }

    /** The language servers LSP4IJ gives the opened file. */
    private List<LanguageServerItem> servers(PsiFile file) {
        fixture.openFileInEditor(file.getVirtualFile());
        return await(LanguageServiceAccessor.getInstance(fixture.getProject())
                .getLanguageServers(file, f -> true, f -> true));
    }

    /**
     * The diagnostics LSP4IJ holds for the open `file`, the ones the editor
     * shows, once they match (60 s). LSP4IJ pulls them after each change.
     */
    private List<Diagnostic> diagnosticsUntil(PsiFile file, Predicate<List<Diagnostic>> wanted) {
        List<LanguageServerItem> items = servers(file);
        assertEquals(1, items.size());
        return diagnosticsUntil(file, () -> List.of(items.get(0).getServerWrapper()), wanted);
    }

    /** As above, from whichever of the `wrappers` has the file open. */
    private static List<Diagnostic> diagnosticsUntil(
            PsiFile file, Supplier<Collection<LanguageServerWrapper>> wrappers, Predicate<List<Diagnostic>> wanted) {
        var vfile = file.getVirtualFile();
        long end = System.nanoTime() + 60_000_000_000L;
        List<Diagnostic> last = List.of();
        while (System.nanoTime() < end) {
            var doc = wrappers.get().stream()
                    .flatMap(w -> w.getOpenedDocuments().stream())
                    .filter(d -> d.getFile().equals(vfile)).findFirst().orElse(null);
            if (doc != null) {
                last = List.copyOf(doc.getDiagnostics());
                if (wanted.test(last)) return last;
            }
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            sleep(100);
        }
        fail("no matching diagnostics in 60 s; last: " + last);
        return last;
    }

    private static boolean hasError(List<Diagnostic> ds) {
        return ds.stream().anyMatch(d -> d.getSeverity() == DiagnosticSeverity.Error);
    }

    public void testTheBundleHasTheGrammars() {
        var bundles = new TurtleTextMateBundles().getBundles();
        assertEquals(1, bundles.size());
        var reader = TextMateService.getInstance().readBundle(bundles.get(0).getPath());
        assertNotNull("the bundle does not read", reader);
        List<String> matchers = kotlin.sequences.SequencesKt.toList(reader.readGrammars()).stream()
                .flatMap(g -> g.getFileNameMatchers().stream())
                .map(Object::toString)
                .sorted()
                .toList();
        assertEquals(List.of("Extension(extension=nq)", "Extension(extension=nt)", "Extension(extension=ofn)",
                "Extension(extension=rq)", "Extension(extension=ru)", "Extension(extension=sparql)",
                "Extension(extension=trig)", "Extension(extension=ttl)", "Extension(extension=turtle)"), matchers);
    }

    public void testTurtleLspServesTheFileTypesAndNoOther() {
        for (String name : List.of("a.ttl", "a.trig", "a.nt", "a.nq", "a.jsonld", "a.ofn", "a.rdf", "a.owx", "a.rq")) {
            PsiFile file = fixture.addFileToProject(name, "");
            List<LanguageServerItem> items = servers(file);
            assertEquals(name, List.of(TurtleLanguageServerFactory.SERVER_ID),
                    items.stream().map(i -> i.getServerDefinition().getId()).toList());
        }
        PsiFile text = fixture.addFileToProject("a.txt", "ex:a ex:b ex:c .\n");
        fixture.openFileInEditor(text.getVirtualFile());
        assertEmpty(await(LanguageServiceAccessor.getInstance(fixture.getProject())
                .getLanguageServers(text, f -> true, f -> true)));
    }

    /**
     * As in the IDE: no configured path, and nothing asks LSP4IJ for the
     * server; opening the file starts the binary the plugin bundles.
     */
    public void testOpeningAFileStartsTheBundledServer() {
        TurtleLspSettings.getInstance().getState().serverPath = "";
        Path bundled = TurtleLanguageServerFactory.bundled();
        assertNotNull("no plugin folder", bundled);
        assertTrue("the test sandbox has no server at " + bundled, Files.isExecutable(bundled));
        PsiFile file = fixture.addFileToProject("open.ttl", "ex:a ex:b ex:c .\n");
        fixture.openFileInEditor(file.getVirtualFile());
        var accessor = LanguageServiceAccessor.getInstance(fixture.getProject());
        diagnosticsUntil(file, () -> accessor.getStartedServers().stream()
                .filter(w -> w.getServerDefinition().getId().equals(TurtleLanguageServerFactory.SERVER_ID))
                .toList(), ServerInTheIdeTest::hasError);
    }

    /** A reference lens runs `turtle.showReferences`, a client command: LSP4IJ looks it up as an action. */
    public void testTheReferenceLensCommandIsAnAction() {
        assertInstanceOf(ActionManager.getInstance().getAction("turtle.showReferences"), ShowReferencesAction.class);
    }

    public void testAnUndeclaredPrefixInTurtleIsAnError() {
        PsiFile file = fixture.addFileToProject("a.ttl", "ex:a ex:b ex:c .\n");
        diagnosticsUntil(file, ds -> ds.stream().anyMatch(d ->
                d.getSeverity() == DiagnosticSeverity.Error && d.toString().contains("undeclared-prefix")));
    }

    public void testASparqlSyntaxErrorIsAnError() {
        PsiFile file = fixture.addFileToProject("q.rq", "SELECT ?s WHERE { ?s ?p }\n");
        diagnosticsUntil(file, ServerInTheIdeTest::hasError);
    }

    public void testAnEditInTheIdeReachesTheServer() {
        PsiFile file = fixture.addFileToProject("fix.ttl", "ex:a ex:b ex:c .\n");
        diagnosticsUntil(file, ServerInTheIdeTest::hasError);
        WriteCommandAction.runWriteCommandAction(fixture.getProject(), () ->
                fixture.getEditor().getDocument().insertString(0, "@prefix ex: <http://example.org/> .\n"));
        diagnosticsUntil(file, ds -> !hasError(ds));
    }
}
