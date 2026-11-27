import 'package:flutter/material.dart';
import 'rust_ffi.dart';

class OrganizationScreen extends StatefulWidget {
  const OrganizationScreen({super.key});

  @override
  State<OrganizationScreen> createState() => _OrganizationScreenState();
}

class _OrganizationScreenState extends State<OrganizationScreen> {
  Map<String, dynamic> _workspaceInfo = {};
  bool _isLoading = true;

  @override
  void initState() {
    super.initState();
    _loadWorkspaceData();
  }

  void _loadWorkspaceData() {
    setState(() {
      _isLoading = true;
    });
    try {
      final info = RustFfi.getWorkspaceInfo();
      setState(() {
        _workspaceInfo = info;
        _isLoading = false;
      });
    } catch (e) {
      debugPrint('[Org Screen] Loading failed: $e');
      setState(() {
        _isLoading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final String orgName = _workspaceInfo['workspace_name'] ?? 'megnix AI Corp';
    final String workspaceId = _workspaceInfo['workspace_id'] ?? 'ws-12345678-abcd-ef01-2345-6789abcdef01';
    final String ownerId = _workspaceInfo['owner_id'] ?? 'owner-123';
    final String licenseTier = _workspaceInfo['license_tier'] ?? 'Pro';

    return Scaffold(
      backgroundColor: const Color(0xFF0B0C10),
      appBar: AppBar(
        backgroundColor: const Color(0xFF191C24),
        title: const Text(
          'Workspace & Organization',
          style: TextStyle(fontWeight: FontWeight.w800, letterSpacing: -0.5, color: Colors.white),
        ),
        elevation: 0,
      ),
      body: _isLoading
          ? const Center(
              child: CircularProgressIndicator(
                color: Color(0xFF8A2BE2),
              ),
            )
          : SingleChildScrollView(
              padding: const EdgeInsets.all(16.0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  _buildHeaderCard(orgName, licenseTier),
                  const SizedBox(height: 24),
                  _buildSectionTitle('Workspace Details'),
                  const SizedBox(height: 8),
                  _buildDetailTile('Workspace Name', orgName, Icons.business),
                  _buildDetailTile('Workspace ID', workspaceId, Icons.workspaces, isMonospace: true),
                  _buildDetailTile('Owner ID', ownerId, Icons.account_circle, isMonospace: true),
                  const SizedBox(height: 24),
                  _buildSectionTitle('Licensing'),
                  const SizedBox(height: 8),
                  _buildLicensingCard(licenseTier),
                ],
              ),
            ),
    );
  }

  Widget _buildHeaderCard(String orgName, String tier) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(24),
      decoration: BoxDecoration(
        gradient: const LinearGradient(
          colors: [Color(0xFF8A2BE2), Color(0xFF6366F1)],
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
        ),
        borderRadius: BorderRadius.circular(20),
        boxShadow: [
          BoxShadow(
            color: const Color(0xFF8A2BE2).withValues(alpha: 0.3),
            blurRadius: 15,
            offset: const Offset(0, 8),
          ),
        ],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            decoration: BoxDecoration(
              color: Colors.white.withValues(alpha: 0.15),
              borderRadius: BorderRadius.circular(100),
            ),
            child: Text(
              '$tier Active',
              style: const TextStyle(color: Colors.white, fontWeight: FontWeight.bold, fontSize: 12),
            ),
          ),
          const SizedBox(height: 20),
          Text(
            orgName,
            style: const TextStyle(color: Colors.white, fontSize: 24, fontWeight: FontWeight.bold, letterSpacing: -0.5),
          ),
          const SizedBox(height: 4),
          const Text(
            'Secure mesh workspace domain',
            style: TextStyle(color: Colors.white70, fontSize: 13),
          ),
        ],
      ),
    );
  }

  Widget _buildSectionTitle(String title) {
    return Text(
      title,
      style: const TextStyle(
        color: Colors.white,
        fontSize: 16,
        fontWeight: FontWeight.bold,
      ),
    );
  }

  Widget _buildDetailTile(String label, String value, IconData icon, {bool isMonospace = false}) {
    return Container(
      margin: const EdgeInsets.only(bottom: 10),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: const Color(0xFF191C24),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: Colors.white.withValues(alpha: 0.04)),
      ),
      child: Row(
        children: [
          Icon(icon, color: Colors.grey[500], size: 20),
          const SizedBox(width: 16),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  label,
                  style: TextStyle(color: Colors.grey[500], fontSize: 11, fontWeight: FontWeight.bold),
                ),
                const SizedBox(height: 4),
                Text(
                  value,
                  style: TextStyle(
                    color: Colors.white,
                    fontSize: 14,
                    fontFamily: isMonospace ? 'monospace' : null,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildLicensingCard(String tier) {
    final bool isPro = tier.toLowerCase().contains('pro');
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: const Color(0xFF191C24),
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: Colors.white.withValues(alpha: 0.04)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              const Icon(Icons.verified_user, color: Colors.greenAccent, size: 22),
              const SizedBox(width: 10),
              Text(
                isPro ? 'Multi-Slot Workspace License' : 'Single-Slot License',
                style: const TextStyle(color: Colors.white, fontWeight: FontWeight.bold, fontSize: 14),
              ),
            ],
          ),
          const SizedBox(height: 12),
          Text(
            isPro
                ? 'Your organization is registered with support for multiple active mesh nodes sharing control, synchronization log streams, and input capture channels.'
                : 'Free tier limits synchronization to a single active peer node slot. Upgrade your licensing from the PC client dashboard to link up additional mesh devices.',
            style: TextStyle(color: Colors.grey[400], fontSize: 12, height: 1.5),
          ),
        ],
      ),
    );
  }
}
