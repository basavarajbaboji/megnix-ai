
import 'package:flutter/material.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'rust_ffi.dart';
import 'pairing_service.dart';
import 'mesh_nodes_screen.dart';
import 'organization_screen.dart';
import 'remote_desktop_screen.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  RustFfi.init();
  await PairingService.initialize();
  runApp(const MegnixMobileApp());
}

class MegnixMobileApp extends StatelessWidget {
  const MegnixMobileApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Megnix Mobile Connect',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        brightness: Brightness.dark,
        primaryColor: const Color(0xFF8A2BE2),
        scaffoldBackgroundColor: const Color(0xFF0B0C10),
        colorScheme: const ColorScheme.dark(
          primary: Color(0xFF8A2BE2),
          secondary: Color(0xFF6366F1),
          surface: Color(0xFF191C24),
          error: Color(0xFFEF4444),
        ),
        fontFamily: 'Outfit',
      ),
      home: const MainNavigationShell(),
    );
  }
}

class MainNavigationShell extends StatefulWidget {
  const MainNavigationShell({super.key});

  @override
  State<MainNavigationShell> createState() => _MainNavigationShellState();
}

class _MainNavigationShellState extends State<MainNavigationShell>
    with WidgetsBindingObserver {
  int _currentIndex = 0;

  final List<Widget> _screens = [
    const DashboardTab(),
    const MeshNodesScreen(),
    const OrganizationScreen(),
    const RemoteDesktopScreen(),
  ];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      PairingService.scheduleReconnect(immediate: true);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: IndexedStack(index: _currentIndex, children: _screens),
      bottomNavigationBar: Theme(
        data: Theme.of(context).copyWith(canvasColor: const Color(0xFF191C24)),
        child: BottomNavigationBar(
          currentIndex: _currentIndex,
          onTap: (index) {
            setState(() {
              _currentIndex = index;
            });
          },
          type: BottomNavigationBarType.fixed,
          selectedItemColor: const Color(0xFF8A2BE2),
          unselectedItemColor: Colors.grey[500],
          showSelectedLabels: true,
          showUnselectedLabels: true,
          selectedLabelStyle: const TextStyle(
            fontWeight: FontWeight.bold,
            fontSize: 11,
          ),
          unselectedLabelStyle: const TextStyle(fontSize: 10),
          items: const [
            BottomNavigationBarItem(
              icon: Icon(Icons.dashboard_rounded),
              label: 'Dashboard',
            ),
            BottomNavigationBarItem(
              icon: Icon(Icons.devices_rounded),
              label: 'Mesh Nodes',
            ),
            BottomNavigationBarItem(
              icon: Icon(Icons.business_rounded),
              label: 'Organization',
            ),
            BottomNavigationBarItem(
              icon: Icon(Icons.monitor_rounded),
              label: 'Remote Screen',
            ),
          ],
        ),
      ),
    );
  }
}

class DashboardTab extends StatefulWidget {
  const DashboardTab({super.key});

  @override
  State<DashboardTab> createState() => _DashboardTabState();
}

class _DashboardTabState extends State<DashboardTab> {
  String _pairingMessage = "Ready to pair with desktop node.";

  @override
  void initState() {
    super.initState();
    PairingService.connectionState.addListener(_connectionChanged);
  }

  @override
  void dispose() {
    PairingService.connectionState.removeListener(_connectionChanged);
    super.dispose();
  }

  void _connectionChanged() {
    if (!mounted) return;
    setState(() {
      _pairingMessage = switch (PairingService.connectionState.value) {
        SessionConnectionState.unpaired => 'Ready to pair with desktop node.',
        SessionConnectionState.standby =>
          'Desktop unavailable. Session preserved; reconnecting automatically.',
        SessionConnectionState.connecting => 'Reconnecting to desktop node...',
        SessionConnectionState.connected =>
          'Connected with persistent session.',
        SessionConnectionState.revoked =>
          'This device has been revoked by the desktop.',
      };
    });
  }

  void _triggerPairingScanner() {
    showDialog(
      context: context,
      builder: (BuildContext context) {
        return const QrScannerOverlayDialog();
      },
    ).then((result) {
      if (result != null && result is String && result.trim().isNotEmpty) {
        setState(() {
          _pairingMessage = 'Connecting to desktop endpoint...';
        });

        // Trigger REST pairing handshake POST
        PairingService.verifyPairing(result.trim()).then((res) {
          setState(() {
            if (res['success'] == true) {
              _pairingMessage =
                  '🟢 Successfully paired and registered in local TrustStore!';
            } else {
              _pairingMessage =
                  '🔴 Pairing verification failed: ${res['message']}';
            }
          });
        });
      }
    });
  }

  Future<void> _disconnect() async {
    await PairingService.disconnect();
    if (mounted) {
      setState(() {
        _pairingMessage = 'Disconnected from active desktop.';
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = PairingService.connectionState.value;
    final bool isPaired = PairingService.isPaired();
    final bool isConnected = state == SessionConnectionState.connected;

    return Scaffold(
      backgroundColor: const Color(0xFF0B0C10),
      appBar: AppBar(
        backgroundColor: const Color(0xFF191C24),
        title: const Text(
          'Megnix Mobile Connect',
          style: TextStyle(
            fontWeight: FontWeight.w800,
            letterSpacing: -0.5,
            color: Colors.white,
          ),
        ),
        elevation: 0,
      ),
      body: SingleChildScrollView(
        padding: const EdgeInsets.all(24.0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _buildMeshStatusCard(isPaired, isConnected),
            const SizedBox(height: 24),
            const Text(
              'Quick Actions',
              style: TextStyle(
                color: Colors.white,
                fontSize: 16,
                fontWeight: FontWeight.bold,
              ),
            ),
            const SizedBox(height: 12),
            if (!isPaired)
              _buildActionCard(
                'Scan Desktop QR',
                'Pair this device to your desktop workspace securely.',
                Icons.qr_code_scanner,
                const Color(0xFF8A2BE2),
                _triggerPairingScanner,
              )
            else
              _buildActionCard(
                'Disconnect Peer',
                'Remove link and clear session credentials.',
                Icons.link_off,
                const Color(0xFFEF4444),
                () {
                  _disconnect();
                },
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildMeshStatusCard(bool isPaired, bool isConnected) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: const Color(0xFF191C24),
        borderRadius: BorderRadius.circular(20),
        border: Border.all(color: Colors.white.withValues(alpha: 0.05)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Text(
                isConnected
                    ? 'Connected to Mesh'
                    : isPaired
                    ? 'Standby Mode'
                    : 'Not Paired',
                style: const TextStyle(
                  color: Colors.white,
                  fontSize: 18,
                  fontWeight: FontWeight.bold,
                ),
              ),
              Container(
                width: 10,
                height: 10,
                decoration: BoxDecoration(
                  color: isConnected ? Colors.greenAccent : Colors.amberAccent,
                  shape: BoxShape.circle,
                  boxShadow: [
                    BoxShadow(
                      color:
                          (isConnected
                                  ? Colors.greenAccent
                                  : Colors.amberAccent)
                              .withValues(alpha: 0.5),
                      blurRadius: 8,
                      spreadRadius: 2,
                    ),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 12),
          Text(
            _pairingMessage,
            style: TextStyle(
              color: Colors.grey[400],
              fontSize: 13,
              height: 1.4,
            ),
          ),
          if (isPaired) ...[
            const SizedBox(height: 20),
            const Divider(color: Colors.white12, height: 1),
            const SizedBox(height: 16),
            _buildStatusDetail(
              'Endpoint IP',
              PairingService.getPairedIp() ?? '',
            ),
            _buildStatusDetail(
              'Port',
              PairingService.getPairedPort()?.toString() ?? '',
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildStatusDetail(String label, String value) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 8.0),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          Text(label, style: TextStyle(color: Colors.grey[500], fontSize: 12)),
          Text(
            value,
            style: const TextStyle(
              color: Colors.white,
              fontSize: 12,
              fontFamily: 'monospace',
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildActionCard(
    String title,
    String desc,
    IconData icon,
    Color color,
    VoidCallback onTap,
  ) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(16),
      child: Container(
        padding: const EdgeInsets.all(20),
        decoration: BoxDecoration(
          color: const Color(0xFF191C24),
          borderRadius: BorderRadius.circular(16),
          border: Border.all(color: Colors.white.withValues(alpha: 0.04)),
        ),
        child: Row(
          children: [
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: color.withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(12),
              ),
              child: Icon(icon, color: color, size: 24),
            ),
            const SizedBox(width: 16),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    title,
                    style: const TextStyle(
                      color: Colors.white,
                      fontWeight: FontWeight.bold,
                      fontSize: 15,
                    ),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    desc,
                    style: TextStyle(
                      color: Colors.grey[400],
                      fontSize: 12,
                      height: 1.3,
                    ),
                  ),
                ],
              ),
            ),
            Icon(Icons.chevron_right, color: Colors.grey[600]),
          ],
        ),
      ),
    );
  }
}

class QrScannerOverlayDialog extends StatefulWidget {
  const QrScannerOverlayDialog({super.key});

  @override
  State<QrScannerOverlayDialog> createState() => _QrScannerOverlayDialogState();
}

class _QrScannerOverlayDialogState extends State<QrScannerOverlayDialog>
    with SingleTickerProviderStateMixin {
  late AnimationController _animationController;
  final MobileScannerController _scannerController = MobileScannerController(
    detectionSpeed: DetectionSpeed.noDuplicates,
    facing: CameraFacing.back,
  );
  bool _isScanCompleted = false;

  @override
  void initState() {
    super.initState();
    _animationController = AnimationController(
      vsync: this,
      duration: const Duration(seconds: 2),
    )..repeat(reverse: true);
  }

  @override
  void dispose() {
    _animationController.dispose();
    _scannerController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Dialog(
      backgroundColor: const Color(0xFF191C24),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(24)),
      child: Container(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Text(
              'Scan Desktop QR Code',
              style: TextStyle(
                color: Colors.white,
                fontSize: 18,
                fontWeight: FontWeight.bold,
              ),
            ),
            const SizedBox(height: 16),

            // Live Camera Scanner Box
            Container(
              width: 250,
              height: 250,
              decoration: BoxDecoration(
                color: Colors.black26,
                borderRadius: BorderRadius.circular(16),
                border: Border.all(color: const Color(0xFF8A2BE2), width: 2),
              ),
              clipBehavior: Clip.antiAlias,
              child: Stack(
                children: [
                  MobileScanner(
                    controller: _scannerController,
                    onDetect: (capture) {
                      if (_isScanCompleted) return;
                      final List<Barcode> barcodes = capture.barcodes;
                      for (final barcode in barcodes) {
                        final String? code = barcode.rawValue;
                        if (code != null && code.trim().isNotEmpty) {
                          _isScanCompleted = true;
                          Navigator.of(context).pop(code.trim());
                          break;
                        }
                      }
                    },
                  ),
                  AnimatedBuilder(
                    animation: _animationController,
                    builder: (context, child) {
                      return Positioned(
                        top: _animationController.value * 240 + 5,
                        left: 10,
                        right: 10,
                        child: Container(
                          height: 3,
                          decoration: BoxDecoration(
                            color: const Color(0xFF00E676),
                            boxShadow: [
                              BoxShadow(
                                color: const Color(0xFF00E676).withValues(alpha: 0.8),
                                blurRadius: 8,
                                spreadRadius: 1,
                              ),
                            ],
                          ),
                        ),
                      );
                    },
                  ),
                ],
              ),
            ),

            const SizedBox(height: 20),
            const Text(
              'Point your camera at the QR code on your desktop screen.',
              textAlign: TextAlign.center,
              style: TextStyle(
                color: Colors.grey,
                fontSize: 12,
              ),
            ),
            const SizedBox(height: 20),

            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              children: [
                TextButton(
                  onPressed: () => Navigator.of(context).pop(),
                  child: const Text(
                    'Cancel',
                    style: TextStyle(color: Colors.grey),
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
