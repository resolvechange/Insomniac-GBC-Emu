/**
 * GBC Emulator Cast Receiver
 *
 * This receiver application handles video/audio streaming from the
 * GBC emulator desktop application to a Chromecast device.
 */

// DOM elements
const video = document.getElementById('video');
const loading = document.getElementById('loading');
const overlay = document.getElementById('overlay');
const statusDot = document.getElementById('status-dot');
const statusText = document.getElementById('status-text');
const gameTitle = document.getElementById('game-title');
const gameSubtitle = document.getElementById('game-subtitle');

// Cast Receiver context
const context = cast.framework.CastReceiverContext.getInstance();
const playerManager = context.getPlayerManager();

// State
let isPlaying = false;
let mediaSource = null;
let sourceBuffer = null;
let overlayTimeout = null;

/**
 * Initialize the Cast Receiver
 */
function initializeReceiver() {
    console.log('Initializing GBC Cast Receiver...');

    // Configure player options
    const playbackConfig = new cast.framework.PlaybackConfig();
    playbackConfig.autoResumeDuration = 5;

    // Set up player manager event handlers
    playerManager.setMessageInterceptor(
        cast.framework.messages.MessageType.LOAD,
        loadRequestData => {
            console.log('LOAD request received:', loadRequestData);

            // Update UI with game info if provided
            if (loadRequestData.media && loadRequestData.media.metadata) {
                const metadata = loadRequestData.media.metadata;
                if (metadata.title) {
                    gameTitle.textContent = metadata.title;
                }
                if (metadata.subtitle) {
                    gameSubtitle.textContent = metadata.subtitle;
                }
            }

            return loadRequestData;
        }
    );

    // Handle playback events
    playerManager.addEventListener(
        cast.framework.events.EventType.PLAYER_LOADING,
        () => {
            console.log('Player loading...');
            updateStatus('connecting', 'Loading...');
        }
    );

    playerManager.addEventListener(
        cast.framework.events.EventType.PLAYER_LOAD_COMPLETE,
        () => {
            console.log('Player load complete');
            onPlaybackStarted();
        }
    );

    playerManager.addEventListener(
        cast.framework.events.EventType.PLAYING,
        () => {
            console.log('Playback started');
            onPlaybackStarted();
        }
    );

    playerManager.addEventListener(
        cast.framework.events.EventType.PAUSE,
        () => {
            console.log('Playback paused');
            updateStatus('connecting', 'Paused');
            showOverlay();
        }
    );

    playerManager.addEventListener(
        cast.framework.events.EventType.ERROR,
        event => {
            console.error('Player error:', event);
            updateStatus('disconnected', 'Error');
        }
    );

    playerManager.addEventListener(
        cast.framework.events.EventType.ENDED,
        () => {
            console.log('Playback ended');
            updateStatus('disconnected', 'Ended');
            showLoading();
        }
    );

    // Set up custom message handling for frame data
    context.addCustomMessageListener('urn:x-cast:gbc.emulator', message => {
        handleCustomMessage(message);
    });

    // Start the receiver
    const options = new cast.framework.CastReceiverOptions();
    options.disableIdleTimeout = true; // Keep receiver alive
    options.maxInactivity = 3600; // 1 hour max inactivity

    context.start(options);
    console.log('Cast Receiver started');
}

/**
 * Handle custom messages from the sender
 */
function handleCustomMessage(message) {
    const data = message.data;

    switch (data.type) {
        case 'frame':
            // Handle raw frame data (for custom streaming)
            handleFrameData(data.payload);
            break;

        case 'audio':
            // Handle audio data
            handleAudioData(data.payload);
            break;

        case 'metadata':
            // Update game metadata
            if (data.title) gameTitle.textContent = data.title;
            if (data.subtitle) gameSubtitle.textContent = data.subtitle;
            showOverlay();
            break;

        case 'ping':
            // Respond to ping for latency measurement
            context.sendCustomMessage('urn:x-cast:gbc.emulator', message.senderId, {
                type: 'pong',
                timestamp: data.timestamp
            });
            break;

        default:
            console.log('Unknown message type:', data.type);
    }
}

/**
 * Handle incoming video frame data
 */
function handleFrameData(frameData) {
    if (!sourceBuffer || sourceBuffer.updating) {
        return;
    }

    try {
        const buffer = Uint8Array.from(atob(frameData), c => c.charCodeAt(0));
        sourceBuffer.appendBuffer(buffer);
    } catch (e) {
        console.error('Error appending frame:', e);
    }
}

/**
 * Handle incoming audio data
 */
function handleAudioData(audioData) {
    // Audio is typically handled through the media stream
    // This is for potential custom audio handling
}

/**
 * Set up Media Source Extensions for custom streaming
 */
function setupMediaSource() {
    if (!window.MediaSource) {
        console.error('MediaSource not supported');
        return;
    }

    mediaSource = new MediaSource();
    video.src = URL.createObjectURL(mediaSource);

    mediaSource.addEventListener('sourceopen', () => {
        console.log('MediaSource opened');

        // Create source buffer for H.264/AAC
        const mimeType = 'video/mp4; codecs="avc1.42E01E, mp4a.40.2"';

        if (MediaSource.isTypeSupported(mimeType)) {
            sourceBuffer = mediaSource.addSourceBuffer(mimeType);
            sourceBuffer.mode = 'sequence';

            sourceBuffer.addEventListener('error', e => {
                console.error('SourceBuffer error:', e);
            });

            sourceBuffer.addEventListener('updateend', () => {
                // Ready for next frame
            });
        } else {
            console.error('MIME type not supported:', mimeType);
        }
    });
}

/**
 * Called when playback starts
 */
function onPlaybackStarted() {
    isPlaying = true;
    hideLoading();
    updateStatus('connected', 'Streaming');
    showOverlay();

    // Auto-hide overlay after 5 seconds
    scheduleOverlayHide();
}

/**
 * Update the status indicator
 */
function updateStatus(state, text) {
    statusDot.className = '';

    switch (state) {
        case 'connected':
            statusDot.classList.add('connected');
            break;
        case 'connecting':
            statusDot.classList.add('connecting');
            break;
        case 'disconnected':
            statusDot.classList.add('disconnected');
            break;
    }

    statusText.textContent = text;
}

/**
 * Show the loading screen
 */
function showLoading() {
    loading.style.display = 'block';
    video.style.display = 'none';
}

/**
 * Hide the loading screen
 */
function hideLoading() {
    loading.style.display = 'none';
    video.style.display = 'block';
}

/**
 * Show the overlay
 */
function showOverlay() {
    overlay.classList.remove('hidden');
    scheduleOverlayHide();
}

/**
 * Hide the overlay
 */
function hideOverlay() {
    overlay.classList.add('hidden');
}

/**
 * Schedule the overlay to hide after a delay
 */
function scheduleOverlayHide() {
    if (overlayTimeout) {
        clearTimeout(overlayTimeout);
    }

    overlayTimeout = setTimeout(() => {
        if (isPlaying) {
            hideOverlay();
        }
    }, 5000);
}

// Initialize when the page loads
document.addEventListener('DOMContentLoaded', initializeReceiver);

// Export for debugging
window.gbcReceiver = {
    context,
    playerManager,
    showOverlay,
    hideOverlay,
    updateStatus
};
