import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show ValueNotifier, debugPrint;
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:http/http.dart' as http;

import 'rust_ffi.dart';

class SessionStats {
  final int fps;
  final double bandwidthOut;
  final double bandwidthIn;
  final int avgEncodeMs;
  final int avgDecodeMs;
  final int rttMs;
  final int droppedFrames;

  SessionStats({
    this.fps = 0,
    this.bandwidthOut = 0.0,
    this.bandwidthIn = 0.0,
    this.avgEncodeMs = 0,
    this.avgDecodeMs = 0,
    this.rttMs = 0,
    this.droppedFrames = 0,
  });
}

enum SessionConnectionState {
  unpaired,
  standby,
  connecting,
  connected,
  revoked,
}

class PairingService {
  static const _storage = FlutterSecureStorage();
  static const _storageKey = 'megnix_pairing_v1';
  static const _identityStorageKey = 'megnix_identity_seed_v1';
  static const _capabilities = {
    'capability_version': 1,
    'chat': true,
    'sync': true,
    'notifications': true,
    'remote_desktop': true,
    'screen_stream': true,
    'audio_stream': true,
    'file_transfer': true,
    'clipboard_sync': true,
    'remote_control': true,
  };

  static final ValueNotifier<SessionConnectionState> connectionState =
      ValueNotifier(SessionConnectionState.unpaired);

  static String relayHost = '127.0.0.1';
  static WebSocket? _streamSocket;
  static final StreamController<Uint8List> _frameStreamController = StreamController<Uint8List>.broadcast();
  static Stream<Uint8List> get frameStream => _frameStreamController.stream;
  static final ValueNotifier<SessionStats> sessionStats = ValueNotifier(SessionStats());
  static int _lastFrameSequence = 0;

  static String? _pairedPcIp;
  static int? _pairedPcPort;
  static String? _deviceId;
  static String? _resumeToken;
  static String? _pairedPcPublicKey;
  static String? _pairedRelayUrl;
  static int _reconnectAttempt = 0;
  static Timer? _reconnectTimer;
  static bool _resumeInFlight = false;
  static Timer? _streamWatchdogTimer;

  static void _resetStreamWatchdog() {
    _streamWatchdogTimer?.cancel();
    _streamWatchdogTimer = Timer(const Duration(seconds: 4), () {
      debugPrint('[PairingService] Stream watchdog timeout! Reconnecting screen stream...');
      if (connectionState.value == SessionConnectionState.connected ||
          connectionState.value == SessionConnectionState.connecting) {
        stopScreenStream().then((_) {
          startScreenStream();
        });
      }
    });
  }

  static Future<void> initialize() async {
    connectionState.addListener(() {
      RustFfi.setMockConnectionState(connectionState.value.name);
    });

    final identitySeed = await _storage.read(key: _identityStorageKey);
    if (identitySeed != null) {
      RustFfi.importIdentity(identitySeed);
    } else {
      RustFfi.createIdentity();
      final seed = RustFfi.exportIdentity();
      if (seed != null) {
        await _storage.write(key: _identityStorageKey, value: seed);
      }
    }

    final encoded = await _storage.read(key: _storageKey);
    if (encoded == null) return;

    try {
      final data = json.decode(encoded) as Map<String, dynamic>;
      _pairedPcIp = data['ip'] as String?;
      _pairedPcPort = data['port'] as int?;
      _deviceId = data['device_id'] as String?;
      _resumeToken = data['resume_token'] as String?;
      _pairedPcPublicKey = data['pc_public_key'] as String?;
      _pairedRelayUrl = data['relay_url'] as String?;
      if (isPaired()) {
        connectionState.value = SessionConnectionState.standby;
        scheduleReconnect(immediate: true);
      }
    } catch (error) {
      debugPrint('[Pairing] Ignoring invalid stored pairing state: $error');
      await _storage.delete(key: _storageKey);
    }
  }

  static bool isPaired() =>
      _pairedPcIp != null &&
      _pairedPcPort != null &&
      _deviceId != null &&
      _resumeToken != null;

  static String? getPairedIp() => _pairedPcIp;
  static int? getPairedPort() => _pairedPcPort;

  static Future<Map<String, dynamic>> verifyPairing(String qrPayload) async {
    try {
      Map<String, dynamic> data;
      if (qrPayload.startsWith('http://') || qrPayload.startsWith('https://')) {
        final uri = Uri.parse(qrPayload);
        final query = uri.queryParameters;
        data = {
          'version': 1,
          'desktop_id': query['desktop_id'] ?? '',
          'pairing_token': query['token'] ?? '',
          'public_key': query['public_key'] ?? '',
          'ips': query['ips']?.split(',') ?? [uri.host],
          'port': int.tryParse(query['port'] ?? '') ?? uri.port,
          'relay_url': query['relay_url'] ?? '',
        };
      } else {
        data = json.decode(qrPayload) as Map<String, dynamic>;
      }
      final version = (data['version'] as num?)?.toInt() ?? 1;
      if (version != 1) {
        return {
          'success': false,
          'message': 'Unsupported pairing package version: $version',
        };
      }

      final ips = (data['ips'] as List<dynamic>? ?? const []);
      final port = (data['port'] as num?)?.toInt() ?? 9889;
      final token = (data['pairing_token'] ?? data['token'] ?? '').toString();
      if (ips.isEmpty || token.isEmpty) {
        return {
          'success': false,
          'message': 'Invalid pairing package: missing endpoint or token.',
        };
      }

      if (!RustFfi.hasIdentity()) {
        RustFfi.createIdentity();
      }
      final pubKeyHex = RustFfi.getPublicIdentity();
      if (pubKeyHex == null) {
        return {'success': false, 'message': 'Unable to load device identity.'};
      }

      final deviceId = 'mobile-node-${pubKeyHex.substring(0, 16)}';
      final wsInfo = RustFfi.getWorkspaceInfo();
      final body = {
        'client_device_id': deviceId,
        'client_public_key_hex': pubKeyHex,
        'client_user_id': 'mobile-user-client',
        'client_node_type': 'mobile',
        'client_role': 'member',
        'workspace_id': wsInfo['workspace_id'] ?? 'ws-default',
        'owner_id': wsInfo['owner_id'] ?? 'owner-default',
        'organization_id':
            wsInfo['organization_id'] ?? wsInfo['workspace_name'] ?? 'default',
        'signature_hex': RustFfi.signChallenge(token),
        'challenge_token': token,
        'capabilities': _capabilities,
      };

      String? lastError;
      for (final ipValue in ips) {
        final ip = ipValue.toString();
        try {
          final host = ip.contains(':') && !ip.startsWith('[') ? '[$ip]' : ip;
          final url = Uri.parse('http://$host:$port/api/pairing/verify');
          final response = await http
              .post(
                url,
                headers: {'content-type': 'application/json'},
                body: json.encode(body),
              )
              .timeout(const Duration(seconds: 5));
          if (response.statusCode != 200) {
            lastError =
                'Server error (${response.statusCode}): ${response.body}';
            continue;
          }

          final result = json.decode(response.body) as Map<String, dynamic>;
          final resumeToken = result['session_resume_token'] as String?;
          if (result['status'] == 'success' && resumeToken != null) {
            _pairedPcIp = ip;
            _pairedPcPort = port;
            _deviceId = deviceId;
            _resumeToken = resumeToken;
            _pairedPcPublicKey = data['public_key'] as String?;
            _pairedRelayUrl = data['relay_url'] as String?;
            _reconnectAttempt = 0;
            connectionState.value = SessionConnectionState.connected;
            await _persist();
            return {
              'success': true,
              'message': result['message'] ?? 'Device paired.',
              'trust_level': result['trust_level'],
              'ip': ip,
              'port': port,
            };
          }
        } catch (error) {
          lastError = error.toString();
        }
      }

      connectionState.value = SessionConnectionState.standby;
      return {
        'success': false,
        'message': 'Pairing failed on all endpoints. $lastError',
      };
    } catch (error) {
      return {'success': false, 'message': 'Invalid pairing package: $error'};
    }
  }

  static void scheduleReconnect({bool immediate = false}) {
    if (!isPaired() ||
        connectionState.value == SessionConnectionState.revoked) {
      return;
    }
    _reconnectTimer?.cancel();
    final delays = [0, 2, 5, 10, 30, 60];
    final seconds = immediate
        ? 0
        : delays[_reconnectAttempt.clamp(0, delays.length - 1)];
    _reconnectTimer = Timer(Duration(seconds: seconds), _resumeSession);
  }

  static Future<void> _resumeSession() async {
    if (_resumeInFlight || !isPaired()) return;
    _resumeInFlight = true;
    connectionState.value = SessionConnectionState.connecting;

    try {
      final token = _resumeToken!;
      final response = await http
          .post(
            Uri.parse('http://$_pairedPcIp:$_pairedPcPort/api/session/resume'),
            headers: {'content-type': 'application/json'},
            body: json.encode({
              'client_device_id': _deviceId,
              'session_resume_token': token,
              'signature_hex': RustFfi.signChallenge(token),
              'capabilities': _capabilities,
            }),
          )
          .timeout(const Duration(seconds: 5));

      if (response.statusCode == 200) {
        final result = json.decode(response.body) as Map<String, dynamic>;
        _resumeToken = result['session_resume_token'] as String;
        _reconnectAttempt = 0;
        connectionState.value = SessionConnectionState.connected;
        await _persist();
        return;
      }

      if (response.statusCode == 403) {
        connectionState.value = SessionConnectionState.revoked;
        _reconnectTimer?.cancel();
        return;
      }
      if (response.statusCode == 401) {
        await disconnect();
        return;
      }
      throw Exception('Resume failed with ${response.statusCode}');
    } catch (error) {
      debugPrint('[Pairing] Desktop unavailable; entering standby: $error');
      connectionState.value = SessionConnectionState.standby;
      _reconnectAttempt++;
      scheduleReconnect();
    } finally {
      _resumeInFlight = false;
    }
  }

  static Future<void> _persist() async {
    await _storage.write(
      key: _storageKey,
      value: json.encode({
        'ip': _pairedPcIp,
        'port': _pairedPcPort,
        'device_id': _deviceId,
        'resume_token': _resumeToken,
        'pc_public_key': _pairedPcPublicKey,
        'relay_url': _pairedRelayUrl,
      }),
    );
  }

  static Future<void> disconnect() async {
    _reconnectTimer?.cancel();
    _pairedPcIp = null;
    _pairedPcPort = null;
    _deviceId = null;
    _resumeToken = null;
    _pairedPcPublicKey = null;
    _pairedRelayUrl = null;
    _reconnectAttempt = 0;
    connectionState.value = SessionConnectionState.unpaired;
    await _storage.delete(key: _storageKey);
  }

  static Timer? _heartbeatTimer;
  static int _frameCount = 0;
  static int _byteCount = 0;
  static Timer? _statsTimer;
  static DateTime? _lastStatsTime;

  static String _generateUuid() {
    final random = Random.secure();
    final values = List<int>.generate(16, (i) => random.nextInt(256));
    values[6] = (values[6] & 0x0f) | 0x40; // set version to 4
    values[8] = (values[8] & 0x3f) | 0x80; // set variant to 10
    final hex = values.map((b) => b.toRadixString(16).padLeft(2, '0')).toList();
    return '${hex[0]}${hex[1]}${hex[2]}${hex[3]}-'
        '${hex[4]}${hex[5]}-'
        '${hex[6]}${hex[7]}-'
        '${hex[8]}${hex[9]}-'
        '${hex[10]}${hex[11]}${hex[12]}${hex[13]}${hex[14]}${hex[15]}';
  }

  static void _updateStats(int byteLength) {
    _frameCount++;
    _byteCount += byteLength;
  }

  static void _startStatsTimer() {
    _frameCount = 0;
    _byteCount = 0;
    _lastStatsTime = DateTime.now();
    _statsTimer = Timer.periodic(const Duration(seconds: 1), (timer) {
      final now = DateTime.now();
      if (_lastStatsTime == null) return;
      final seconds = now.difference(_lastStatsTime!).inMilliseconds / 1000.0;
      if (seconds <= 0) return;
      
      final currentFps = (_frameCount / seconds).round();
      final bandwidthInKB = (_byteCount / 1024.0 / seconds);
      
      sessionStats.value = SessionStats(
        fps: currentFps,
        bandwidthIn: bandwidthInKB,
        bandwidthOut: 0.1,
        rttMs: sessionStats.value.rttMs,
        avgDecodeMs: 2,
        avgEncodeMs: 15,
        droppedFrames: 0,
      );
      
      _frameCount = 0;
      _byteCount = 0;
      _lastStatsTime = now;
    });
  }

  static void _stopStatsTimer() {
    _statsTimer?.cancel();
    _statsTimer = null;
  }

  static Future<void> startScreenStream() async {
    if (_streamSocket != null) return;
    _lastFrameSequence = 0;
    connectionState.value = SessionConnectionState.connecting;

    try {
      if (_deviceId == null) {
        final pubKeyHex = RustFfi.getPublicIdentity();
        if (pubKeyHex != null) {
          _deviceId = 'mobile-node-${pubKeyHex.substring(0, 16)}';
        }
      }
      
      final wsInfo = RustFfi.getWorkspaceInfo();
      final workspaceId = wsInfo['workspace_id'] ?? 'ws-default';
      
      String url;
      if (_pairedRelayUrl != null && _pairedRelayUrl!.isNotEmpty) {
        url = _pairedRelayUrl!;
        if (!url.startsWith('ws://') && !url.startsWith('wss://')) {
          url = 'ws://$url';
        }
        if (!url.endsWith('/ws')) {
          if (url.endsWith('/')) {
            url = '${url}ws';
          } else {
            url = '$url/ws';
          }
        }
      } else {
        final host = _pairedPcIp ?? '127.0.0.1';
        url = 'ws://$host:9890/ws';
      }
      debugPrint('[PairingService] Connecting to relay: $url');
      _streamSocket = await WebSocket.connect(url).timeout(const Duration(seconds: 5));
      debugPrint('[PairingService] WebSocket connection established.');

      // 1. Send registration message
      final regMsg = {
        'node_id': _deviceId,
        'workspace_id': workspaceId,
        'node_type': 'mobile',
      };
      _streamSocket!.add(json.encode(regMsg));

      // 2. Ephemeral key and handshake payload
      final ephemeralPublicHex = RustFfi.generateEphemeralKey();
      final handshakePayload = {
        'ephemeral_public_hex': ephemeralPublicHex,
      };
      final payloadBytes = utf8.encode(json.encode(handshakePayload));

      final handshakeEnvelope = {
        'event_id': _generateUuid(),
        'correlation_id': null,
        'workspace_id': workspaceId,
        'node_id': _deviceId,
        'target_node_id': _pairedPcPublicKey,
        'timestamp': DateTime.now().millisecondsSinceEpoch,
        'channel': 'control',
        'event_type': 'handshake',
        'protocol_version': 1,
        'payload': base64.encode(payloadBytes),
      };

      _streamSocket!.add(json.encode(handshakeEnvelope));

      // Spawn heartbeat keep-alive
      _heartbeatTimer = Timer.periodic(const Duration(seconds: 10), (timer) {
        if (_streamSocket != null) {
          _streamSocket!.add('ping');
        }
      });

      // 3. Listen to incoming envelopes
      _streamSocket!.listen(
        (data) {
          try {
            String text;
            if (data is String) {
              text = data;
            } else if (data is List<int>) {
              text = utf8.decode(data);
            } else {
              return;
            }

            final envelope = json.decode(text) as Map<String, dynamic>;
            final eventType = envelope['event_type'] as String?;

            if (eventType == 'handshake') {
              final payloadB64 = envelope['payload'] as String;
              final payloadBytes = base64.decode(payloadB64);
              final payloadJson = json.decode(utf8.decode(payloadBytes)) as Map<String, dynamic>;
              final pcEphemeralPublicHex = payloadJson['ephemeral_public_hex'] as String;

              final success = RustFfi.deriveSessionKey(pcEphemeralPublicHex);
              debugPrint('[PairingService] Session key derived: $success');
              if (success) {
                connectionState.value = SessionConnectionState.connected;
                _startStatsTimer();
                _resetStreamWatchdog();
              }
            } else if (eventType == 'stream_event') {
              final correlationId = envelope['correlation_id'] as String?;
              if (correlationId != null) {
                final sequence = int.tryParse(correlationId) ?? 0;
                if (sequence < _lastFrameSequence) {
                  return;
                }
                _lastFrameSequence = sequence;

                final payloadB64 = envelope['payload'] as String;
                final ciphertext = base64.decode(payloadB64);
                
                final nonce = Uint8List(12);
                final seqBytes = ByteData(8);
                seqBytes.setUint64(0, sequence, Endian.big);
                nonce.setRange(0, 8, seqBytes.buffer.asUint8List());

                final decryptedBytes = RustFfi.decryptPayload(ciphertext, nonce);
                if (decryptedBytes != null) {
                  _frameStreamController.add(decryptedBytes);
                  _updateStats(decryptedBytes.length);
                  _resetStreamWatchdog();

                  final timestamp = envelope['timestamp'] as num?;
                  if (timestamp != null) {
                    final latency = DateTime.now().millisecondsSinceEpoch - timestamp.toInt();
                    sessionStats.value = SessionStats(
                      fps: sessionStats.value.fps,
                      bandwidthIn: sessionStats.value.bandwidthIn,
                      bandwidthOut: sessionStats.value.bandwidthOut,
                      rttMs: latency.clamp(0, 1000),
                      avgDecodeMs: sessionStats.value.avgDecodeMs,
                      avgEncodeMs: sessionStats.value.avgEncodeMs,
                      droppedFrames: sessionStats.value.droppedFrames,
                    );
                  }
                }
              }
            }
          } catch (e) {
            debugPrint('[PairingService] Error parsing incoming envelope: $e');
          }
        },
        onError: (e) {
          debugPrint('[PairingService] WebSocket error in stream: $e');
          stopScreenStream();
        },
        onDone: () {
          debugPrint('[PairingService] WebSocket closed.');
          stopScreenStream();
        },
      );
      _resetStreamWatchdog();
    } catch (e) {
      debugPrint('[PairingService] Failed to start screen stream: $e');
      connectionState.value = SessionConnectionState.standby;
      stopScreenStream();
    }
  }

  static Future<void> stopScreenStream() async {
    _stopStatsTimer();
    _streamWatchdogTimer?.cancel();
    _streamWatchdogTimer = null;
    _heartbeatTimer?.cancel();
    _heartbeatTimer = null;
    if (_streamSocket != null) {
      try {
        await _streamSocket!.close();
      } catch (_) {}
      _streamSocket = null;
    }
    connectionState.value = SessionConnectionState.standby;
  }

  static void sendInputEvent(Map<String, dynamic> event) {
    if (_streamSocket == null || _pairedPcPublicKey == null || _deviceId == null) return;

    final workspaceId = RustFfi.getWorkspaceInfo()['workspace_id'] ?? 'ws-default';
    final eventId = _generateUuid();
    final nonce = Uint8List.fromList(utf8.encode(eventId.substring(0, 12)));

    String eventType;
    if (event.containsKey('MouseMove')) {
      eventType = 'mouse_input';
    } else if (event.containsKey('MouseClick')) {
      eventType = 'mouse_input';
    } else if (event.containsKey('Touch')) {
      eventType = 'touch_input';
    } else if (event.containsKey('Keyboard')) {
      eventType = 'keyboard_input';
    } else {
      eventType = 'clipboard_sync';
    }

    final plain = utf8.encode(json.encode(event));
    final encrypted = RustFfi.encryptPayload(Uint8List.fromList(plain), nonce);
    if (encrypted == null) return;

    final envelope = {
      'event_id': eventId,
      'correlation_id': null,
      'workspace_id': workspaceId,
      'node_id': _deviceId,
      'target_node_id': _pairedPcPublicKey,
      'timestamp': DateTime.now().millisecondsSinceEpoch,
      'channel': 'input',
      'event_type': eventType,
      'protocol_version': 1,
      'payload': base64.encode(encrypted),
    };

    try {
      _streamSocket!.add(json.encode(envelope));
    } catch (e) {
      debugPrint('[PairingService] Error sending input event: $e');
    }
  }

  static void setStreamQuality(String quality) {
    if (_streamSocket == null || _pairedPcPublicKey == null || _deviceId == null) return;

    final workspaceId = RustFfi.getWorkspaceInfo()['workspace_id'] ?? 'ws-default';
    final payloadBytes = utf8.encode(quality.toLowerCase());

    final envelope = {
      'event_id': _generateUuid(),
      'correlation_id': null,
      'workspace_id': workspaceId,
      'node_id': _deviceId,
      'target_node_id': _pairedPcPublicKey,
      'timestamp': DateTime.now().millisecondsSinceEpoch,
      'channel': 'control',
      'event_type': 'capability_negotiation',
      'protocol_version': 1,
      'payload': base64.encode(payloadBytes),
    };

    try {
      _streamSocket!.add(json.encode(envelope));
    } catch (e) {
      debugPrint('[PairingService] Error setting stream quality: $e');
    }
  }
}
