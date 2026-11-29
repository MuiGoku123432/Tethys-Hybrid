package dev.tethys.nativebridge;

/**
 * Thrown when the Rust engine reports an error (an {@code EngineError}) or a native export
 * rejects its arguments. The message is the engine's own error text. The native stays usable.
 * {@link TethysOldSaveException} marks the one failure the mod words differently.
 */
public class TethysEngineException extends RuntimeException {
    private static final long serialVersionUID = 1L;

    /** Called by the native error policy through {@code ThrowNew}. */
    public TethysEngineException(String message) {
        super(message);
    }
}
