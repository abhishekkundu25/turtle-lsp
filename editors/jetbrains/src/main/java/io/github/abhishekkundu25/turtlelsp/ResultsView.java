package io.github.abhishekkundu25.turtlelsp;

import com.google.gson.JsonObject;
import com.intellij.openapi.Disposable;
import java.util.function.Consumer;
import javax.swing.JComponent;
import org.jetbrains.annotations.NotNull;

/**
 * A Query Results tab's page: draws the views {@link QueryResults} sends and
 * hands back what the user asks for. The messages are the VS Code panel's
 * ({@code ready}, {@code rerun} with {@code reasoning}, {@code drawn} with
 * {@code status}), but {@code copy} and {@code export} carry the text itself
 * ({@code text}, and {@code format} for an export), made by the page.
 */
interface ResultsView extends Disposable {
    @NotNull JComponent component();

    /**
     * Draws {@code {phase, reasoning?, message?, result?}}, given as JSON text
     * (made off the EDT once for a result), {@code result} as the server
     * answered it.
     */
    void show(@NotNull String view);

    /** Where the page's messages go, on the EDT. */
    void onMessage(@NotNull Consumer<JsonObject> handler);
}
