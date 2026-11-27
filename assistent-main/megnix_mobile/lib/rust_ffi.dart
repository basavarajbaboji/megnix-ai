import 'dart:ffi' as ffi;
import 'dart:io' show Platform;
import 'dart:convert';
import 'dart:typed_data';
import 'package:ffi/ffi.dart';
import 'package:flutter/foundation.dart' show debugPrint;

typedef _MobileHasIdentityFunc = ffi.Bool Function();
typedef _MobileCreateIdentityFunc =
    ffi.Int32 Function(ffi.Pointer<Utf8> outPubHex);
typedef _MobileGetPublicIdentityFunc = ffi.Pointer<Utf8> Function();
typedef _MobileSignChallengeFunc =
    ffi.Int32 Function(
      ffi.Pointer<Utf8> challenge,
      ffi.Pointer<Utf8> outSigHex,
    );
typedef _MobileGetStringFunc = ffi.Pointer<Utf8> Function();
typedef _MobileFreeStringFunc = ffi.Void Function(ffi.Pointer<Utf8>);
typedef _MobileImportIdentityFunc = ffi.Int32 Function(ffi.Pointer<Utf8>);

typedef _MobileGenerateEphemeralKeyFunc =
    ffi.Int32 Function(ffi.Pointer<Utf8> outPubHex);
typedef _MobileDeriveSessionKeyFunc =
    ffi.Int32 Function(ffi.Pointer<Utf8> pcPubHex);
typedef _MobileDecryptPayloadFunc =
    ffi.Int32 Function(
      ffi.Pointer<ffi.Uint8> ciphertextPtr,
      ffi.Size ciphertextLen,
      ffi.Pointer<ffi.Uint8> noncePtr,
      ffi.Size nonceLen,
      ffi.Pointer<ffi.Uint8> outPlainPtr,
    );
typedef _MobileEncryptPayloadFunc =
    ffi.Int32 Function(
      ffi.Pointer<ffi.Uint8> plainPtr,
      ffi.Size plainLen,
      ffi.Pointer<ffi.Uint8> noncePtr,
      ffi.Size nonceLen,
      ffi.Pointer<ffi.Uint8> outCipherPtr,
    );

class RustFfi {
  static bool _useMock = false;
  static ffi.DynamicLibrary? _lib;

  // Mock in-memory state when native binary is absent
  static String? _mockPublicKey;
  static String? _mockIdentitySeed;

  static void init() {
    try {
      if (Platform.isAndroid) {
        _lib = ffi.DynamicLibrary.open('libmegnix_mobile_ffi.so');
      } else if (Platform.isIOS) {
        _lib = ffi.DynamicLibrary.process();
      } else if (Platform.isWindows) {
        // Look in workspace target debug folder or locally
        _lib = ffi.DynamicLibrary.open('megnix_mobile_ffi.dll');
      } else {
        _useMock = true;
      }
    } catch (e) {
      debugPrint(
        '[FFI] Native megnix_mobile_ffi library not found. Using FFI simulator fallback: $e',
      );
      _useMock = true;
    }
  }

  static bool hasIdentity() {
    if (_useMock) {
      return _mockPublicKey != null;
    }
    try {
      final func = _lib!
          .lookupFunction<_MobileHasIdentityFunc, bool Function()>(
            'mobile_has_identity',
          );
      return func();
    } catch (e) {
      debugPrint('[FFI Error] mobile_has_identity failed: $e');
      return false;
    }
  }

  static String createIdentity() {
    if (_useMock) {
      // Simulate generating 32-byte public key (64 hex characters)
      _mockPublicKey =
          '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';
      _mockIdentitySeed =
          'abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789';
      return _mockPublicKey!;
    }

    try {
      final func = _lib!
          .lookupFunction<
            _MobileCreateIdentityFunc,
            int Function(ffi.Pointer<Utf8>)
          >('mobile_create_identity');

      // Pre-allocate buffer for hex string (64 chars + 1 null terminator = 65 bytes)
      final outBuffer = calloc<ffi.Char>(65);
      final result = func(outBuffer.cast<Utf8>());

      if (result == 0) {
        final pubKey = outBuffer.cast<Utf8>().toDartString();
        calloc.free(outBuffer);
        return pubKey;
      } else {
        calloc.free(outBuffer);
        throw Exception('Failed to generate identity in Rust: $result');
      }
    } catch (e) {
      debugPrint(
        '[FFI Error] mobile_create_identity failed, using simulator backup: $e',
      );
      _useMock = true;
      return createIdentity();
    }
  }

  static String? exportIdentity() {
    if (_useMock) return _mockIdentitySeed;
    try {
      final func = _lib!
          .lookupFunction<_MobileGetStringFunc, ffi.Pointer<Utf8> Function()>(
            'mobile_export_identity',
          );
      final ptr = func();
      if (ptr == ffi.nullptr) return null;
      return _readAndFreeString(ptr);
    } catch (e) {
      debugPrint('[FFI Error] mobile_export_identity failed: $e');
      return null;
    }
  }

  static bool importIdentity(String seedHex) {
    if (_useMock) {
      _mockIdentitySeed = seedHex;
      _mockPublicKey =
          '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';
      return true;
    }
    final seedPtr = seedHex.toNativeUtf8();
    try {
      final func = _lib!
          .lookupFunction<
            _MobileImportIdentityFunc,
            int Function(ffi.Pointer<Utf8>)
          >('mobile_import_identity');
      return func(seedPtr) == 0;
    } catch (e) {
      debugPrint('[FFI Error] mobile_import_identity failed: $e');
      return false;
    } finally {
      calloc.free(seedPtr);
    }
  }

  static String? getPublicIdentity() {
    if (_useMock) {
      return _mockPublicKey;
    }

    try {
      final func = _lib!
          .lookupFunction<
            _MobileGetPublicIdentityFunc,
            ffi.Pointer<Utf8> Function()
          >('mobile_get_public_identity');

      final ptr = func();
      if (ptr == ffi.nullptr) return null;
      return _readAndFreeString(ptr);
    } catch (e) {
      debugPrint('[FFI Error] mobile_get_public_identity failed: $e');
      return null;
    }
  }

  static String signChallenge(String challengeToken) {
    if (_useMock) {
      // Return mock signature hex (128 characters)
      return 'a' * 128;
    }

    try {
      final func = _lib!
          .lookupFunction<
            _MobileSignChallengeFunc,
            int Function(ffi.Pointer<Utf8>, ffi.Pointer<Utf8>)
          >('mobile_sign_challenge');

      final tokenPtr = challengeToken.toNativeUtf8();
      // Pre-allocate buffer for signature hex (128 chars + 1 null terminator = 129 bytes)
      final outBuffer = calloc<ffi.Char>(129);

      final result = func(tokenPtr, outBuffer.cast<Utf8>());
      calloc.free(tokenPtr);

      if (result == 0) {
        final signature = outBuffer.cast<Utf8>().toDartString();
        calloc.free(outBuffer);
        return signature;
      } else {
        calloc.free(outBuffer);
        throw Exception('Failed to sign challenge in Rust: $result');
      }
    } catch (e) {
      debugPrint(
        '[FFI Error] mobile_sign_challenge failed, using simulator backup: $e',
      );
      return 'a' * 128;
    }
  }

  static Map<String, dynamic> getWorkspaceInfo() {
    if (_useMock) {
      return {
        "workspace_id": "ws-12345678-abcd-ef01-2345-6789abcdef01",
        "workspace_name": "megnix AI Corp (Simulated)",
        "owner_id": "owner-123",
        "license_tier": "Pro (Standard)",
      };
    }

    try {
      final func = _lib!
          .lookupFunction<_MobileGetStringFunc, ffi.Pointer<Utf8> Function()>(
            'mobile_get_workspace_info',
          );
      final ptr = func();
      final jsonStr = _readAndFreeString(ptr);
      return json.decode(jsonStr) as Map<String, dynamic>;
    } catch (e) {
      debugPrint('[FFI Error] mobile_get_workspace_info failed: $e');
      return {};
    }
  }

  static List<dynamic> getMeshNodes() {
    if (_useMock) {
      return [
        {
          "device_id": "desktop-peer-abc123xyz",
          "node_type": "Desktop (PC)",
          "trust_level": "Trusted",
          "last_seen_str": "🟢 Online",
          "permissions": [
            "control_mouse",
            "control_keyboard",
            "read_clipboard",
            "write_clipboard",
          ],
        },
        {
          "device_id": "server-peer-789qwe",
          "node_type": "Server (Production)",
          "trust_level": "Trusted",
          "last_seen_str": "🔴 Offline",
          "permissions": ["read_clipboard"],
        },
      ];
    }

    try {
      final func = _lib!
          .lookupFunction<_MobileGetStringFunc, ffi.Pointer<Utf8> Function()>(
            'mobile_get_mesh_nodes',
          );
      final ptr = func();
      final jsonStr = _readAndFreeString(ptr);
      return json.decode(jsonStr) as List<dynamic>;
    } catch (e) {
      debugPrint('[FFI Error] mobile_get_mesh_nodes failed: $e');
      return [];
    }
  }

  static Map<String, dynamic> getPairingStatus() {
    if (_useMock) {
      return {
        "status": "idle",
        "message": "Ready to scan desktop challenge QR code.",
      };
    }

    try {
      final func = _lib!
          .lookupFunction<_MobileGetStringFunc, ffi.Pointer<Utf8> Function()>(
            'mobile_get_pairing_status',
          );
      final ptr = func();
      final jsonStr = _readAndFreeString(ptr);
      return json.decode(jsonStr) as Map<String, dynamic>;
    } catch (e) {
      debugPrint('[FFI Error] mobile_get_pairing_status failed: $e');
      return {};
    }
  }

  static String _mockConnectionState = "Disconnected";

  static void setMockConnectionState(String state) {
    _mockConnectionState = state;
  }

  static String getConnectionState() {
    if (_useMock) {
      return _mockConnectionState;
    }

    try {
      final func = _lib!
          .lookupFunction<_MobileGetStringFunc, ffi.Pointer<Utf8> Function()>(
            'mobile_get_connection_state',
          );
      final ptr = func();
      return _readAndFreeString(ptr);
    } catch (e) {
      debugPrint('[FFI Error] mobile_get_connection_state failed: $e');
      return "Disconnected";
    }
  }

  // Helper to read dynamically allocated C-string from Rust and free its heap memory
  static String _readAndFreeString(ffi.Pointer<Utf8> ptr) {
    if (ptr == ffi.nullptr) return '';
    final str = ptr.toDartString();
    try {
      final freeFunc = _lib!
          .lookupFunction<
            _MobileFreeStringFunc,
            void Function(ffi.Pointer<Utf8>)
          >('mobile_free_string');
      freeFunc(ptr);
    } catch (e) {
      debugPrint('[FFI Error] Failed to free Rust allocated string memory: $e');
    }
    return str;
  }

  static String generateEphemeralKey() {
    if (_useMock) {
      return '0' * 64;
    }
    try {
      final func = _lib!
          .lookupFunction<
            _MobileGenerateEphemeralKeyFunc,
            int Function(ffi.Pointer<Utf8>)
          >('mobile_generate_ephemeral_key');
      final outBuffer = calloc<ffi.Char>(65);
      final result = func(outBuffer.cast<Utf8>());
      if (result == 0) {
        final key = outBuffer.cast<Utf8>().toDartString();
        calloc.free(outBuffer);
        return key;
      } else {
        calloc.free(outBuffer);
        throw Exception('Failed to generate ephemeral key: $result');
      }
    } catch (e) {
      debugPrint('[FFI Error] mobile_generate_ephemeral_key failed: $e');
      return '0' * 64;
    }
  }

  static bool deriveSessionKey(String pcPubHex) {
    if (_useMock) return true;
    final pcPubPtr = pcPubHex.toNativeUtf8();
    try {
      final func = _lib!
          .lookupFunction<
            _MobileDeriveSessionKeyFunc,
            int Function(ffi.Pointer<Utf8>)
          >('mobile_derive_session_key');
      return func(pcPubPtr) == 0;
    } catch (e) {
      debugPrint('[FFI Error] mobile_derive_session_key failed: $e');
      return false;
    } finally {
      calloc.free(pcPubPtr);
    }
  }

  static Uint8List? decryptPayload(Uint8List ciphertext, Uint8List nonce) {
    if (_useMock) return ciphertext;
    try {
      final func = _lib!
          .lookupFunction<
            _MobileDecryptPayloadFunc,
            int Function(
              ffi.Pointer<ffi.Uint8>,
              int,
              ffi.Pointer<ffi.Uint8>,
              int,
              ffi.Pointer<ffi.Uint8>,
            )
          >('mobile_decrypt_payload');

      final cipherPtr = calloc<ffi.Uint8>(ciphertext.length);
      final noncePtr = calloc<ffi.Uint8>(nonce.length);
      final plainPtr = calloc<ffi.Uint8>(ciphertext.length);

      for (var i = 0; i < ciphertext.length; i++) {
        cipherPtr[i] = ciphertext[i];
      }
      for (var i = 0; i < nonce.length; i++) {
        noncePtr[i] = nonce[i];
      }

      final plainLen = func(cipherPtr, ciphertext.length, noncePtr, nonce.length, plainPtr);
      if (plainLen > 0) {
        final decrypted = Uint8List(plainLen);
        for (var i = 0; i < plainLen; i++) {
          decrypted[i] = plainPtr[i];
        }
        calloc.free(cipherPtr);
        calloc.free(noncePtr);
        calloc.free(plainPtr);
        return decrypted;
      }
      calloc.free(cipherPtr);
      calloc.free(noncePtr);
      calloc.free(plainPtr);
      return null;
    } catch (e) {
      debugPrint('[FFI Error] mobile_decrypt_payload failed: $e');
      return null;
    }
  }

  static Uint8List? encryptPayload(Uint8List plain, Uint8List nonce) {
    if (_useMock) return plain;
    try {
      final func = _lib!
          .lookupFunction<
            _MobileEncryptPayloadFunc,
            int Function(
              ffi.Pointer<ffi.Uint8>,
              int,
              ffi.Pointer<ffi.Uint8>,
              int,
              ffi.Pointer<ffi.Uint8>,
            )
          >('mobile_encrypt_payload');

      final plainPtr = calloc<ffi.Uint8>(plain.length);
      final noncePtr = calloc<ffi.Uint8>(nonce.length);
      final cipherPtr = calloc<ffi.Uint8>(plain.length + 16);

      for (var i = 0; i < plain.length; i++) {
        plainPtr[i] = plain[i];
      }
      for (var i = 0; i < nonce.length; i++) {
        noncePtr[i] = nonce[i];
      }

      final cipherLen = func(plainPtr, plain.length, noncePtr, nonce.length, cipherPtr);
      if (cipherLen > 0) {
        final encrypted = Uint8List(cipherLen);
        for (var i = 0; i < cipherLen; i++) {
          encrypted[i] = cipherPtr[i];
        }
        calloc.free(plainPtr);
        calloc.free(noncePtr);
        calloc.free(cipherPtr);
        return encrypted;
      }
      calloc.free(plainPtr);
      calloc.free(noncePtr);
      calloc.free(cipherPtr);
      return null;
    } catch (e) {
      debugPrint('[FFI Error] mobile_encrypt_payload failed: $e');
      return null;
    }
  }
}
